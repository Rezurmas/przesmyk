//! Połączenia między sparowanymi komputerami: droga wprost, przekaźnik i zapas dla listów.
//!
//! Każda osoba ma dwa tory. „Dom” idzie drogą wprost albo przez przekaźnik i niesie wszystko. „Zapas” idzie między
//! „drzwiami”, zawsze przez przekaźnik, i niesie tylko listy, gdy główna droga milknie.
//!
//! - [`wezel`]: cały komputer i wykonanie [`Siec`], [`straznik`]: to, co dzieje się w tle.
//! - [`osoba`]: stan jednej osoby, [`rozmowa`]: jej zadania w sieci, [`brama`]: obietnica dana w [`Siec::osoby`].
//! - [`wybor`], [`dzwonienie`], [`przekazniki`], [`grzeczny`]: same decyzje, bez sieci.
//!
//! Zgadywanie portu przez trudny router dojdzie w [`osoba::Osoba`] obok zwykłego dzwonienia: jako jeszcze jeden
//! `Telefon`, z adresami, które trzeba sprawdzić. Wybór głównego połączenia przyjmie go bez zmian, bo to zwykła próba.

mod brama;
mod czasy;
mod dzwonienie;
mod grzeczny;
mod lacze;
mod listy;
mod obcy;
mod opis;
mod osoba;
mod plik;
mod powitanie;
mod predkosc;
mod przekazniki;
mod punkty;
mod ramka;
mod router;
mod rozmowa;
mod sterowanie;
mod straznik;
mod strumien;
mod transport;
mod wezel;
mod wybor;
mod wyjscie;
mod zapora;

use std::sync::Arc;

use anyhow::Context;
use spotkanie::{Drzwi, Granice, Katalog, KonfigDrzwi};
use tokio::sync::mpsc;
use wspolne::{
    kod::Kod,
    styki::{Odbiorca, Siec, ZdarzenieSieci},
    tozsamosc::Tozsamosc,
};

pub use przekazniki::Przekazniki;

use czasy::Czasy;
use osoba::Tor;
use punkty::{Gniazda, Punkty};
use wezel::{Czesci, Polaczenia, Wezel};

/// Tyle zdarzeń może czekać na silnik, zanim zaczną czekać w naszej kolejce.
const ZDARZEN: usize = 256;

pub struct Konfig {
    pub tozsamosc: Arc<Tozsamosc>,
    pub kod: Kod,
    /// Stały port UDP drogi wprost. Zajęty jest zastępowany innym, a jaki naprawdę wyszedł, mówi [`Siec::port`].
    pub port: Option<u16>,
    pub przekazniki: Przekazniki,
    pub katalog: Arc<dyn Katalog>,
    /// Gniazda tylko na 127.0.0.1 i ::1, a przekaźniki także po `http`. Do prób.
    pub tylko_petla: bool,
    pub przyjmuj_nowych: bool,
    /// Przy którym czekaliśmy ostatnio. Od niego zaczynamy, zanim skończy się pierwszy pomiar.
    pub ostatni_przekaznik: Option<String>,
}

pub async fn uruchom(k: Konfig, odbiorca: Arc<dyn Odbiorca>) -> anyhow::Result<(Arc<dyn Siec>, mpsc::Receiver<ZdarzenieSieci>)> {
    let ostatni = k.ostatni_przekaznik.and_then(|u| u.parse().ok());
    let s = Start {
        tozsamosc: k.tozsamosc.clone(),
        gniazda: Gniazda::Port { port: k.port, petla: k.tylko_petla },
        petla: k.tylko_petla,
        ostatni,
        przekazniki: k.przekazniki,
        czasy: Czasy::default(),
    };
    let (wezel, zdarzenia) = s.otworz(odbiorca).await?;
    let (drzwi, mut pukania) = Drzwi::nowe(KonfigDrzwi {
        punkt: wezel.punkty.drzwi.clone(),
        tozsamosc: k.tozsamosc,
        kod: k.kod,
        katalog: k.katalog,
        przekazniki: wezel.lista.adresy(),
        granice: Granice::default(),
    });
    drzwi.przyjmuj_nowych(k.przyjmuj_nowych);
    drzwi.moj_przekaznik(wezel.przekaznik().url);
    let _ = wezel.obcy.set(Arc::new(drzwi));
    let w = wezel.clone();
    wezel.zadania.spawn(async move {
        loop {
            tokio::select! {
                _ = w.koniec.cancelled() => return,
                p = pukania.recv() => match p {
                    Some(p) => w.zglos(ZdarzenieSieci::Pukanie(p)),
                    None => return,
                },
            }
        }
    });
    Ok((ruszaj(wezel), zdarzenia))
}

struct Start {
    tozsamosc: Arc<Tozsamosc>,
    gniazda: Gniazda,
    petla: bool,
    ostatni: Option<iroh::RelayUrl>,
    przekazniki: Przekazniki,
    czasy: Czasy,
}

impl Start {
    async fn otworz(self, odbiorca: Arc<dyn Odbiorca>) -> anyhow::Result<(Arc<Wezel>, mpsc::Receiver<ZdarzenieSieci>)> {
        let znany = self.ostatni.and_then(|u| self.przekazniki.ustawienia(&u));
        let pierwszy = || self.przekazniki.adresy().first().and_then(|u| self.przekazniki.ustawienia(u));
        let przekaznik = znany.or_else(pierwszy).context("lista przekaźników jest pusta")?;
        let url = przekaznik.url.clone();
        let punkty = Punkty::otworz(&self.tozsamosc, self.gniazda, przekaznik).await?;
        let (zdarzenia, mut kolejka) = mpsc::unbounded_channel();
        let wezel = Wezel::nowy(Czesci {
            tozsamosc: self.tozsamosc,
            czasy: self.czasy,
            petla: self.petla,
            punkty,
            lista: self.przekazniki,
            przekaznik: url,
            odbiorca,
            zdarzenia,
        });
        // Silnik bywa zajęty zapisem, a połączenia nie mogą na niego czekać.
        let (do_silnika, zdarzenia) = mpsc::channel(ZDARZEN);
        let koniec = wezel.koniec.clone();
        wezel.zadania.spawn(async move {
            let przekazuj = async {
                while let Some(z) = kolejka.recv().await {
                    if do_silnika.send(z).await.is_err() {
                        return;
                    }
                }
            };
            tokio::select! {
                _ = przekazuj => {}
                _ = koniec.cancelled() => {}
            }
        });
        Ok((wezel, zdarzenia))
    }
}

fn ruszaj(wezel: Arc<Wezel>) -> Arc<dyn Siec> {
    for tor in [Tor::Dom, Tor::Zapas] {
        wezel.zadania.spawn(wezel.clone().przyjmuj(tor));
    }
    wezel.pilnuj();
    Arc::new(Polaczenia(wezel))
}

#[cfg(test)]
mod proby;
