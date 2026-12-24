//! Porównanie słów i wymiana kluczy, gdy drzwi są już otwarte. Obie strony robią to samo, różni je tylko rola.

use std::time::Duration;

use iroh::{TransportAddr, endpoint::ConnectionError};
use tokio::{
    sync::mpsc,
    time::{sleep, timeout},
};
use vodozemac::{Curve25519PublicKey, sas::Sas};
use wspolne::{
    kod::Kod,
    okno::PowodKonca,
    styki::{DecyzjaSpotkania, NowyZnajomy, Spotkanie, ZdarzenieSpotkania},
    teraz_ms,
    tozsamosc::{Punkt, Tozsamosc},
};

use crate::{
    uzgodnienie::{Rola, Wspolne, zobowiazanie},
    wiadomosci::{Tor, Wiadomosc, Zerwane},
};

/// Tyle ma druga strona na to, co robi program, a nie człowiek.
pub const KROK: Duration = Duration::from_secs(15);
/// Kod zamknięcia po udanym spotkaniu. Każdy inny, także zerwanie, znaczy, że coś nie doszło.
const GOTOWE: u32 = 1;
/// Zdarzeń w całym spotkaniu jest najwyżej sześć, więc kolejka nigdy się nie zapełni.
const ZDARZEN: usize = 16;

/// Nasz koniec tego, co trzyma okno. Bez względu na to, jak skończy się zadanie, okno dostaje ostatnie słowo.
pub struct Ui {
    zdarzenia: mpsc::Sender<ZdarzenieSpotkania>,
    pub decyzje: mpsc::Receiver<DecyzjaSpotkania>,
    skonczone: bool,
}

impl Ui {
    pub fn nowe() -> (Self, Spotkanie) {
        let ((zdarzenia, z), (d, decyzje)) = (mpsc::channel(ZDARZEN), mpsc::channel(4));
        (Self { zdarzenia, decyzje, skonczone: false }, Spotkanie { zdarzenia: z, decyzje: d })
    }

    pub fn mow(&self, z: ZdarzenieSpotkania) {
        let _ = self.zdarzenia.try_send(z);
    }

    pub fn koniec(mut self, wynik: Result<NowyZnajomy, PowodKonca>) {
        self.skonczone = true;
        self.mow(match wynik {
            Ok(z) => ZdarzenieSpotkania::Gotowe(Box::new(z)),
            Err(p) => ZdarzenieSpotkania::Koniec(p),
        });
    }

    /// Wraca, gdy człowiek zamknął okno spotkania. Decyzje sprzed czasu pomija.
    pub async fn porzucone(&mut self) {
        while self.decyzje.recv().await.is_some() {}
    }
}

impl Drop for Ui {
    fn drop(&mut self) {
        if !self.skonczone {
            self.mow(ZdarzenieSpotkania::Koniec(PowodKonca::Zerwane));
        }
    }
}

impl From<Zerwane> for PowodKonca {
    fn from(_: Zerwane) -> Self {
        Self::Zerwane
    }
}

/// Od otwartych drzwi do nowego znajomego. Zanim funkcja wróci, połączenie jest zamknięte po obu stronach.
pub async fn porownaj(mut t: Tor, rola: Rola, kod: Kod, tozsamosc: &Tozsamosc, ile: Duration, ui: &mut Ui) -> Result<NowyZnajomy, PowodKonca> {
    let przekaznik = t.p.paths().iter().find(|d| d.is_selected()).and_then(|d| match d.remote_addr() {
        TransportAddr::Relay(u) => Some(u.to_string()),
        _ => None,
    });
    let wynik = kroki(&mut t, rola, tozsamosc, ile, ui).await;
    if wynik == Err(PowodKonca::Rozne) {
        let _ = t.pisak.pisz(&Wiadomosc::RozniSie).await;
        doslane(&mut t).await;
    }
    t.p.close(if wynik.is_ok() { GOTOWE } else { 0 }.into(), b"");
    wynik.map(|dom| NowyZnajomy { klucz: t.ich.klucz, kod, dom, drzwi: t.ich, przekaznik })
}

/// Czeka, aż ostatnie zdanie naprawdę dojdzie. Bez tego zamknięcie połączenia potrafiłoby je wyprzedzić.
async fn doslane(t: &mut Tor) -> bool {
    let _ = t.pisak.0.finish();
    match timeout(KROK, t.pisak.0.stopped()).await {
        Ok(Ok(_)) => true,
        // Druga strona skończyła pierwsza i zamknęła, więc ma już od nas wszystko
        Ok(Err(_)) => matches!(t.p.close_reason(), Some(ConnectionError::ApplicationClosed(z)) if z.error_code == GOTOWE.into()),
        Err(_) => false,
    }
}

async fn kroki(
    t: &mut Tor,
    rola: Rola,
    tozsamosc: &Tozsamosc,
    ile: Duration,
    ui: &mut Ui,
) -> Result<wspolne::tozsamosc::PunktPodpisany, PowodKonca> {
    let w = tokio::select! {
        w = timeout(KROK, uzgodnij(t, rola)) => w.map_err(|_| PowodKonca::Zerwane)??,
        _ = ui.porzucone() => return Err(PowodKonca::Zerwane),
    };
    ui.mow(ZdarzenieSpotkania::Porownajcie { wspolny: w.wspolny(), slowa: w.slowa() });

    let (mut ja, mut oni) = (false, false);
    let koniec = sleep(ile);
    tokio::pin!(koniec);
    while !(ja && oni) {
        tokio::select! {
            d = ui.decyzje.recv() => match d {
                Some(DecyzjaSpotkania::Zgadza) if !ja => {
                    ja = true;
                    t.pisak.pisz(&Wiadomosc::Zgadza).await?;
                }
                Some(DecyzjaSpotkania::RozniSie) => return Err(PowodKonca::Rozne),
                Some(_) => {}
                None => return Err(PowodKonca::Zerwane),
            },
            m = t.czytnik.czytaj() => match m?.0 {
                Wiadomosc::Zgadza if !oni => {
                    oni = true;
                    ui.mow(ZdarzenieSpotkania::DrugaStronaPotwierdzila);
                }
                Wiadomosc::RozniSie => return Err(PowodKonca::Rozne),
                _ => return Err(PowodKonca::Zerwane),
            },
            _ = &mut koniec => return Err(PowodKonca::Cisza),
        }
    }

    // Punkt „dom” prowadzi do prawdziwego adresu IP, więc wychodzi dopiero po zgodzie obojga ludzi
    let dom = tozsamosc.podpisz_punkt(Punkt::Dom, teraz_ms());
    let mac = w.mac(&dom);
    t.pisak.pisz(&Wiadomosc::Dom { dom, mac }).await?;
    let (dom, mac) = match timeout(KROK, t.czytnik.czytaj()).await.map_err(|_| PowodKonca::Zerwane)??.0 {
        Wiadomosc::Dom { dom, mac } => (dom, mac),
        Wiadomosc::RozniSie => return Err(PowodKonca::Rozne),
        _ => return Err(PowodKonca::Zerwane),
    };
    let zgodny = dom.klucz == t.ich.klucz && dom.ktory == Punkt::Dom && dom.sprawdz(teraz_ms()).is_ok() && w.sprawdz_mac(&dom, &mac);
    if !zgodny {
        return Err(PowodKonca::Rozne);
    }
    if doslane(t).await { Ok(dom) } else { Err(PowodKonca::Zerwane) }
}

async fn uzgodnij(t: &mut Tor, rola: Rola) -> Result<Wspolne, PowodKonca> {
    let moj = Sas::new();
    let klucz = Wiadomosc::Klucz { sas: moj.public_key().to_base64() };
    let ich = match t.zobowiazanie.take() {
        None => {
            let z = zobowiazanie(&moj.public_key(), &t.pukam);
            t.pisak.pisz(&Wiadomosc::Otwieram { drzwi: t.moje.clone(), zobowiazanie: z }).await?;
            let ich = cudzy_klucz(t).await?;
            t.pisak.pisz(&klucz).await?;
            ich
        }
        Some(z) => {
            t.pisak.pisz(&klucz).await?;
            let ich = cudzy_klucz(t).await?;
            if zobowiazanie(&ich, &t.pukam) != z {
                return Err(PowodKonca::Rozne);
            }
            ich
        }
    };
    Wspolne::nowe(moj, ich, rola, &t.nr, &t.moje, &t.ich).ok_or(PowodKonca::Rozne)
}

async fn cudzy_klucz(t: &mut Tor) -> Result<Curve25519PublicKey, PowodKonca> {
    match t.czytnik.czytaj().await?.0 {
        Wiadomosc::Klucz { sas } => Curve25519PublicKey::from_base64(&sas).map_err(|_| PowodKonca::Zerwane),
        _ => Err(PowodKonca::Zerwane),
    }
}
