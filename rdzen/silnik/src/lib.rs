//! Serce Przesmyku. Jeden wątek przyjmuje po kolei wszystko, co się dzieje: listy z sieci, narzędzia Claude'a,
//! kliknięcia człowieka i postęp plików. Dzięki temu nic nie dzieje się „w trakcie” czegoś innego, a zmiana zgody
//! i wysłanie odpowiedzi nigdy się nie miną.
//!
//! Każde zdarzenie to jedna transakcja w bazie. To, co ma z niej wyniknąć na zewnątrz (potwierdzenie dla nadawcy, dzwonek,
//! karta, uruchomienie Claude'a), zbiera się jako [`skutek::Skutek`] i rusza dopiero, gdy zapis jest trwały.

mod automat;
mod granice;
mod kontekst;
mod listy;
mod ludzie;
mod narzedzia;
mod okno;
mod paczki;
mod pamiec;
pub mod potok;
mod pytania;
mod rozmowy;
mod ruch;
mod skutek;
mod sprawy;
mod teksty;
#[cfg(test)]
mod testy;
mod watek;

#[cfg(feature = "granice")]
pub use granice::KOD_SMIERCI;

use std::{path::PathBuf, sync::Arc, time::Duration};

use anyhow::Result;
use async_trait::async_trait;
use baza::Baza;
use bytes::Bytes;
use tokio::sync::{mpsc, oneshot, watch};
use wspolne::{
    DOBA_MS, Klucz,
    kod::Kod,
    okno::{Polecenie, Ruch, StanOkna, Wynik, ZKarty},
    styki::{Klod, Odbiorca, Pliki, Siec, Strumien, ZdarzeniePlikow, ZdarzenieSieci},
};

use watek::Zdarzenie;

pub struct KonfigSilnika {
    pub wersja: String,
    pub klucz: Klucz,
    /// Klucz „drzwi”, potrzebny do pełnego zaproszenia.
    pub drzwi: Klucz,
    pub kod: Kod,
    /// Folder, w którym każda osoba ma swój podfolder na odebrane pliki.
    pub pobrane: PathBuf,
    pub czasy: Czasy,
    /// Zegar w milisekundach od 1970. W próbach da się go przestawić.
    pub zegar: Arc<dyn Fn() -> i64 + Send + Sync>,
}

/// Wszystkie terminy w jednym miejscu, żeby próby nie musiały czekać minuty na minutę.
#[derive(Clone, Debug)]
pub struct Czasy {
    /// Tyle `przesmyk_zapytaj` czeka na odpowiedź.
    pub narzedzie: Duration,
    /// Tyle list czeka na osobę poza zasięgiem.
    pub zycie_listu_ms: i64,
    /// Po starcie i po przebudzeniu listy dostają jeszcze tyle czasu, zanim wygasną.
    pub laska: Duration,
    /// Karta z przyciskami chowa się po takim czasie bez kliknięcia.
    pub karta: Duration,
    /// Dzwonki z tej samej chwili łączą się w jeden.
    pub dzwonek: Duration,
    /// Kolejne odstępy między próbami wysłania, ostatni się powtarza.
    pub ponawianie: Vec<Duration>,
    pub skrzynka_pelna: Duration,
}

impl Default for Czasy {
    fn default() -> Self {
        let s = Duration::from_secs;
        Self {
            narzedzie: s(wspolne::rura::narzedzia::CZEKANIE_S),
            zycie_listu_ms: 7 * DOBA_MS,
            laska: s(10 * 60),
            karta: s(30),
            dzwonek: Duration::from_millis(250),
            ponawianie: vec![s(1), s(2), s(5), s(10), s(30)],
            skrzynka_pelna: s(60),
        }
    }
}

pub struct Czesci {
    pub siec: Arc<dyn Siec>,
    pub pliki: Arc<dyn Pliki>,
    pub klod: Arc<dyn Klod>,
}

/// O co silnik prosi program, bo sam nie ma okien.
#[derive(Clone, Debug, PartialEq)]
pub enum DoSystemu {
    PokazOkno { sprawa: Option<i64>, odpisz: bool },
    WybierzFolder { osoba: Option<i64> },
    WybierzPliki { osoba: i64, folder: bool },
    PokazFolder(PathBuf),
    Kopiuj(String),
    Autostart(bool),
    UkryjOkno,
    Zakoncz,
}

pub struct Wyjscia {
    pub stan: watch::Receiver<Arc<StanOkna>>,
    pub ruch: mpsc::UnboundedReceiver<Ruch>,
    pub system: mpsc::UnboundedReceiver<DoSystemu>,
}

/// Uchwyt do silnika. Tani w kopiowaniu, wszystkie kopie mówią do tego samego wątku.
#[derive(Clone)]
pub struct Silnik(mpsc::UnboundedSender<Zdarzenie>);

/// Silnik gotowy do startu. Rozdzielone, bo sieć potrzebuje uchwytu silnika, a silnik sieci.
pub struct Rozruch {
    konfig: KonfigSilnika,
    baza: Baza,
    uchwyt: Silnik,
    kolejka: mpsc::UnboundedReceiver<Zdarzenie>,
}

impl Silnik {
    pub fn nowy(konfig: KonfigSilnika, baza: Baza) -> (Self, Rozruch) {
        let (tx, kolejka) = mpsc::unbounded_channel();
        let uchwyt = Self(tx);
        (uchwyt.clone(), Rozruch { konfig, baza, uchwyt, kolejka })
    }

    pub async fn polecenie(&self, p: Polecenie) -> Wynik {
        self.zapytaj(|odp| Zdarzenie::Polecenie { p, odp }).await.unwrap_or_default()
    }
    pub fn z_karty(&self, p: ZKarty) {
        self.podaj(Zdarzenie::ZKarty(p));
    }
    /// Człowiek wybrał folder w systemowym oknie. Bez osoby: dla kogoś, kogo właśnie poznaje.
    pub async fn wybrano_folder(&self, osoba: Option<i64>, folder: PathBuf) -> Wynik {
        self.zapytaj(|odp| Zdarzenie::WybranoFolder { osoba, folder, odp }).await.unwrap_or_default()
    }
    pub async fn wybrano_pliki(&self, osoba: i64, sciezki: Vec<PathBuf>) -> Wynik {
        self.zapytaj(|odp| Zdarzenie::WybranoPliki { osoba, sciezki, odp }).await.unwrap_or_default()
    }
    /// Komputer się obudził.
    pub fn obudzony(&self) {
        self.podaj(Zdarzenie::Obudzony);
    }
    /// Kończy porządnie: przerywa zadania i czeka na zapis tego, co w trakcie.
    pub async fn zakoncz(&self) {
        self.zapytaj(Zdarzenie::Zakoncz).await;
    }

    fn podaj(&self, z: Zdarzenie) {
        let _ = self.0.send(z); // silnik już się skończył, więc nie ma komu
    }
    async fn zapytaj<T>(&self, z: impl FnOnce(oneshot::Sender<T>) -> Zdarzenie) -> Option<T> {
        let (tx, rx) = oneshot::channel();
        self.podaj(z(tx));
        rx.await.ok()
    }
}

impl Rozruch {
    /// Uruchamia wątek silnika. Trzeba wołać z działającego tokio.
    pub fn start(
        self,
        czesci: Czesci,
        mut z_sieci: mpsc::Receiver<ZdarzenieSieci>,
        mut z_plikow: mpsc::UnboundedReceiver<ZdarzeniePlikow>,
    ) -> Result<Wyjscia> {
        let u = self.uchwyt.clone();
        tokio::spawn(async move {
            while let Some(z) = z_sieci.recv().await {
                u.podaj(Zdarzenie::Siec(z));
            }
        });
        let u = self.uchwyt.clone();
        tokio::spawn(async move {
            while let Some(z) = z_plikow.recv().await {
                u.podaj(Zdarzenie::Pliki(z));
            }
        });
        watek::uruchom(self.konfig, self.baza, czesci, self.uchwyt, self.kolejka)
    }
}

pub use potok::uruchom as potok;

#[async_trait]
impl Odbiorca for Silnik {
    async fn list(&self, od: Klucz, tresc: Bytes) -> Option<Bytes> {
        self.zapytaj(|odp| Zdarzenie::ListZSieci { od, tresc, odp }).await.flatten()
    }
    async fn plik(&self, od: Klucz, s: Strumien) {
        self.podaj(Zdarzenie::PlikZSieci { od, s });
    }
}
