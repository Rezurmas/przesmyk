//! Zadania osoby, które czekają na sieć: dzwonienie, obsługa połączenia i strumieni, które przyszły.

use std::{sync::Arc, time::Duration};

use iroh::endpoint::ConnectOptions;
use n0_future::StreamExt;
use noq::{RecvStream, SendStream};
use tokio::time::timeout;
use wspolne::{
    Nr,
    protokol::{ALPN_DOM, ALPN_ZAPAS, MAX_RAMKA},
    teraz_ms,
};

use crate::{
    lacze::{Lacze, PRIORYTET_LISTU},
    osoba::{Osoba, Telefon, Tor},
    plik, powitanie,
    predkosc::Pokretlo,
    ramka,
    sterowanie::{self, Sterowanie},
    strumien::Zrywany,
    transport,
};

/// Największy list na bardzo wolnym łączu. Dłużej nikt nie zajmuje miejsca.
const ODBIOR_LISTU: Duration = Duration::from_secs(60);

impl Osoba {
    pub async fn zadzwon(self: Arc<Self>, tor: Tor, t: Telefon) {
        let w = &self.wezel;
        let (punkt, alpn) = match tor {
            Tor::Dom => (&w.punkty.dom, ALPN_DOM),
            Tor::Zapas => (&w.punkty.drzwi, ALPN_ZAPAS),
        };
        let pokretlo = Pokretlo::nowe(t.predkosc);
        let opcje = ConnectOptions::new().with_transport_config(transport::ustawienia(pokretlo.clone()));
        let rozmowa = async {
            let p = punkt.connect_with_opts(t.adres, alpn, opcje).await?.await?;
            let nasze = w.powitanie(Nr::losowy(), t.proba);
            let odpowiedz = powitanie::dzwoniacy(&p, &nasze, w.czasy.powitanie).await;
            // Numer i rodzaj połączenia nadaliśmy my, więc nie bierzemy ich z odpowiedzi.
            let przyjete = odpowiedz
                .ok()
                .map(|o| powitanie::Powitanie { polaczenie: nasze.polaczenie, proba: nasze.proba, ..o })
                .filter(|o| o.sprawdz(tor, wspolne::Klucz(*p.remote_id().as_bytes()), teraz_ms()) == Ok(self.klucz));
            let udane = przyjete.and_then(|o| self.przyjmij(&p, o, tor, pokretlo)).is_some();
            if !udane {
                p.close(ramka::KOD_ODMOWA, b"");
            }
            anyhow::Ok(udane)
        };
        let udane = matches!(timeout(w.czasy.dzwonienie, rozmowa).await, Ok(Ok(true)));
        tracing::debug!(osoba = %self.klucz.krotko(), ?tor, udane, "dzwonienie");
    }

    /// Żyje tak długo jak połączenie: przyjmuje strumienie i patrzy na drogi.
    pub async fn obsluguj(self: Arc<Self>, l: Arc<Lacze>) {
        let mut drogi = l.p.paths_stream();
        loop {
            tokio::select! {
                biased;
                _ = self.brama.zamknieta() => return,
                d = drogi.next() => match d {
                    Some(_) => self.drogi_zmienione(&l),
                    None => break,
                },
                s = l.p.accept_bi() => match s {
                    Ok((s, r)) => {
                        let (o, l) = (self.clone(), l.clone());
                        self.zadania.spawn(async move { o.brama.przepusc(o.strumien(&l, s, r)).await });
                    }
                    Err(_) => break,
                },
            }
        }
        self.padlo(&l);
    }

    async fn strumien(self: &Arc<Self>, l: &Arc<Lacze>, s: SendStream, mut r: RecvStream) {
        let mut s = Zrywany::nowy(s);
        let mut rodzaj = [0];
        if !matches!(timeout(self.wezel.czasy.powitanie, r.read_exact(&mut rodzaj)).await, Ok(Ok(()))) {
            return;
        }
        match rodzaj[0] {
            ramka::LIST => self.odbierz_list(&mut s, &mut r).await,
            ramka::STEROWANIE => {
                s.zakoncz();
                if let Ok(Ok(b)) = timeout(self.wezel.czasy.powitanie, ramka::odbierz(&mut r, sterowanie::GRANICA)).await {
                    self.sterowanie(l, serde_json::from_slice(&b).unwrap_or(Sterowanie::Nieznane));
                }
            }
            ramka::PLIK if l.tor == Tor::Dom => plik::przyszedl(self, l, s, r).await,
            _ => {}
        }
    }

    async fn odbierz_list(&self, s: &mut Zrywany, r: &mut RecvStream) {
        let Ok(_miejsce) = self.miejsca.acquire().await else { return };
        let Ok(Ok(tresc)) = timeout(ODBIOR_LISTU, ramka::odbierz(r, MAX_RAMKA)).await else { return };
        self.ruch();
        // Nadawca, który się nie doczekał, zamyka strumień i wysyła list od nowa. Porzucony zabrałby miejsce temu nowemu.
        tokio::select! {
            biased;
            _ = self.miejsce_na_list() => {}
            _ = s.stopped() => return,
        }
        let _ = (s.set_priority(PRIORYTET_LISTU), s.set_incremental(false));
        match self.wezel.odbiorca.list(self.klucz, tresc).await {
            Some(odpowiedz) => {
                let _ = ramka::wyslij(s, None, odpowiedz, MAX_RAMKA).await;
            }
            None => {
                let _ = s.reset(ramka::KOD_NIEZAPISANY);
            }
        }
    }
}
