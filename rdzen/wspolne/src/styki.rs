//! Czego silnik potrzebuje od sieci, plików i Claude'a, i co one oddają silnikowi.
//!
//! Prawdziwe wykonanie jest w skrzyniach `siec`, `pliki` i `klod`, a łączy je dopiero program. Próby silnika używają
//! udawanych, więc listy, zgody i kolejki da się sprawdzić bez internetu, bez dysku i bez Claude'a.

use std::{path::PathBuf, sync::Arc};

use async_trait::async_trait;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use thiserror::Error;
use tokio::{
    io::{AsyncRead, AsyncWrite},
    sync::mpsc,
};

use crate::{
    Klucz, Nr,
    kod::{Kod, Zaproszenie},
    okno::{PowodKonca, Wtyczka},
    protokol::Paczka,
    rura::Skrzynka,
    tozsamosc::PunktPodpisany,
};

// ---------------------------------------------------------------- sieć

/// Osoba, z którą mamy być w kontakcie.
#[derive(Clone, Debug, PartialEq)]
pub struct Znajomy {
    /// Klucz Przesmyku. Tylko do niego przywiązane są zgody.
    pub klucz: Klucz,
    /// Ostatni znany punkt bezpośredni.
    pub dom: PunktZnany,
    /// Ostatni znany punkt przez przekaźnik. Służy też zapasowi dla listów.
    pub drzwi: PunktZnany,
    /// Przekaźnik, przez który ostatnio się udało.
    pub przekaznik: Option<String>,
    /// Nie łączymy się i nie odpowiadamy. Druga strona widzi „poza zasięgiem”.
    pub wstrzymany: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PunktZnany {
    pub punkt: Klucz,
    /// Punktu z niższym numerem nie przyjmujemy, nawet z dobrym podpisem.
    pub wersja: u64,
}

impl From<&PunktPodpisany> for PunktZnany {
    fn from(p: &PunktPodpisany) -> Self {
        Self { punkt: p.punkt, wersja: p.wersja }
    }
}

#[derive(Error, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BladSieci {
    #[error("ta osoba jest poza zasięgiem")]
    PozaZasiegiem,
    #[error("nie ma bezpośredniego połączenia")]
    BrakDrogiWprost,
    #[error("druga strona nie potwierdziła na czas")]
    BrakPotwierdzenia,
}

/// Dwukierunkowy strumień pliku. Porzucenie `pisz` bez `shutdown()` zrywa go (`reset`), żeby biblioteka
/// nie dosyłała po cichu resztek, a porzucenie `czytaj` prosi drugą stronę, żeby przestała wysyłać.
pub struct Strumien {
    pub pisz: Box<dyn AsyncWrite + Send + Sync + Unpin>,
    pub czytaj: Box<dyn AsyncRead + Send + Sync + Unpin>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Predkosc {
    /// Własna reguła: zwalnia, gdy rośnie opóźnienie, żeby listy szły szybko.
    #[default]
    Grzeczna,
    /// Zwykłe CUBIC, kosztem szybkości listów.
    Pelna,
    /// Własna reguła, ale nie szybciej niż tyle Mb/s.
    NajwyzejMbit(u32),
}

#[derive(Clone, Debug)]
pub enum Cel {
    Kod(Kod),
    Zaproszenie(Zaproszenie),
}

#[async_trait]
pub trait Siec: Send + Sync + 'static {
    /// Pełna lista znajomych, za każdym razem cała. Gdy funkcja wróci, połączenia osób wstrzymanych i tych,
    /// których już nie ma na liście, są zamknięte, a od nich nic więcej nie trafi do [`Odbiorca`].
    async fn osoby(&self, lista: Vec<Znajomy>);

    /// Jedna próba doręczenia listu. Najpierw główną drogą, po ciszy także zapasem. Wraca z tym, co oddał
    /// [`Odbiorca::list`] po drugiej stronie. Można wołać wiele razy naraz, także z tym samym listem:
    /// powtórkę rozpoznaje odbiorca. Kiedy ponowić, decyduje silnik.
    async fn list(&self, do_kogo: Klucz, tresc: Bytes) -> Result<Bytes, BladSieci>;

    /// Nowy strumień pliku, tylko drogą wprost. Gdy droga zniknie, czytanie i pisanie zwracają błąd.
    async fn plik(&self, do_kogo: Klucz) -> Result<Strumien, BladSieci>;

    fn predkosc(&self, do_kogo: Klucz, p: Predkosc);

    /// Szuka komputera i puka. Wszystko dalej dzieje się w [`Spotkanie`].
    fn zapukaj(&self, cel: Cel) -> Spotkanie;

    /// Wyłączone: pukający widzi to samo, co przy braku reakcji.
    fn przyjmuj_nowych(&self, tak: bool);

    /// Komputer się obudził albo zmieniła się sieć: sprawdź drogi i dzwoń od razu.
    fn obudz(&self);

    /// Po kliknięciu człowieka: prosi router o otwarcie portu (UPnP, NAT-PMP). Fałsz: router nie odpowiedział.
    async fn otworz_port(&self) -> bool;

    /// Stały port UDP drogi wprost, do ręcznej instrukcji.
    fn port(&self) -> u16;

    /// Linijki do pokazania w „Stan łącza” i w dzienniku: przekaźnik, rodzaj sieci, zmiany adresu i portu. Bez adresów IP.
    fn opis(&self) -> Vec<String>;

    async fn zamknij(&self);
}

#[async_trait]
pub trait Odbiorca: Send + Sync + 'static {
    /// List od osoby z listy. Odpowiedź idzie do nadawcy dopiero, gdy ta funkcja wróci, więc wraca po trwałym zapisie.
    /// `None`: zapis się nie udał. Nadawca nie dostaje potwierdzenia i spróbuje jeszcze raz.
    async fn list(&self, od: Klucz, tresc: Bytes) -> Option<Bytes>;

    /// Druga strona otworzyła strumień pliku.
    async fn plik(&self, od: Klucz, s: Strumien);
}

#[derive(Debug)]
pub enum ZdarzenieSieci {
    Lacznosc { kto: Klucz, stan: StanLacza },
    /// Znajomy przedstawił się nowszym punktem albo wrócił przez inny przekaźnik. Do zapisania.
    Adres { kto: Klucz, dom: Option<PunktZnany>, drzwi: Option<PunktZnany>, przekaznik: Option<String> },
    Internet { jest: bool },
    /// Ktoś nowy wpisał nasz kod.
    Pukanie(Spotkanie),
    /// Czy Windows ma regułę, która nie wpuszcza połączeń do programu.
    Zapora { blokuje: bool },
    /// Bez `kto`: u nas. Bez `co`: już nic nie przeszkadza.
    Przeszkoda { kto: Option<Klucz>, co: Option<Przeszkoda> },
}

/// Co po jednej ze stron zwykle zamyka drogę wprost, a człowiek może to sam zmienić. Znajomi mówią to sobie nawzajem.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Przeszkoda {
    Vpn,
    /// Internet z telefonu albo z karty SIM w komputerze.
    Telefon,
    /// Z nowszej wersji programu.
    #[serde(other)]
    Nieznana,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum StanLacza {
    Polaczono {
        wprost: bool,
        ms: u32,
        /// Zegar drugiej strony minus nasz. Potrzebny tylko do zgrania animacji.
        zegar_ms: i64,
    },
    Poza,
}

/// Pierwsze spotkanie dwóch komputerów: od pukania do wymiany kluczy. Po obu stronach wygląda tak samo.
/// Porzucenie przerywa spotkanie, a druga strona widzi wtedy zerwane połączenie.
#[derive(Debug)]
pub struct Spotkanie {
    /// Zawsze kończy się na `Gotowe` albo `Koniec`.
    pub zdarzenia: mpsc::Receiver<ZdarzenieSpotkania>,
    pub decyzje: mpsc::Sender<DecyzjaSpotkania>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ZdarzenieSpotkania {
    /// Wiadomo, kto to jest: klucz naprawdę daje ten kod. Przy pukaniu do nas to pierwsze zdarzenie.
    Kto { klucz: Klucz, kod: Kod },
    /// Zapukaliśmy, czekamy na człowieka po drugiej stronie.
    Puka,
    /// Ludzie porównują przez telefon. Oba pola są takie same po obu stronach.
    Porownajcie { wspolny: String, slowa: [String; 3] },
    DrugaStronaPotwierdzila,
    /// Oboje potwierdzili, a klucze zgadzają się także kryptograficznie. Dopiero teraz wolno kogoś zapisać.
    Gotowe(Box<NowyZnajomy>),
    Koniec(PowodKonca),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecyzjaSpotkania {
    Otworz,
    NieTeraz,
    Zgadza,
    RozniSie,
}

#[derive(Clone, Debug, PartialEq)]
pub struct NowyZnajomy {
    pub klucz: Klucz,
    pub kod: Kod,
    pub dom: PunktPodpisany,
    pub drzwi: PunktPodpisany,
    pub przekaznik: Option<String>,
}

// ---------------------------------------------------------------- pliki

/// Otwiera strumienie plików do jednej osoby.
#[async_trait]
pub trait Kanal: Send + Sync + 'static {
    async fn otworz(&self) -> Result<Strumien, BladSieci>;
}

/// Co będzie wysłane, do zapowiedzi w [`Paczka`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spisane {
    /// Nazwa jedynego pliku albo folderu, a przy kilku na przykład „raport.pdf i 3 inne”.
    pub nazwa: String,
    pub plikow: u64,
    pub bajty: u64,
}

/// Przesyłki plików. Kto, komu i za czyją zgodą, wie silnik. Tu są tylko dane, sumy i miejsce na dysku.
#[async_trait]
pub trait Pliki: Send + Sync + 'static {
    /// Spisuje wskazane pliki i foldery i zapamiętuje spis pod numerem. Niczego jeszcze nie wysyła.
    async fn spisz(&self, nr: Nr, zrodla: Vec<PathBuf>) -> Result<Spisane, BladPlikow>;

    /// Wysyła spisaną paczkę od miejsca, w którym stanęła. Wraca, gdy odbiorca ma całość i sprawdził jej sumę.
    /// Po [`BladPlikow::Droga`] i [`BladPlikow::Nieznana`] silnik woła jeszcze raz później. Porzucenie przerywa od razu.
    async fn wyslij(&self, nr: Nr, kanal: Arc<dyn Kanal>) -> Result<(), BladPlikow>;

    /// Jest zgoda na paczkę: rezerwuje miejsce i od tej chwili przyjmuje jej strumienie, tylko od tej osoby.
    /// Po restarcie silnik woła to od nowa dla każdej otwartej paczki, zanim ruszy sieć. `cel` to folder osoby.
    async fn przyjmij(&self, od: Klucz, co: Paczka, cel: PathBuf) -> Result<(), BladPlikow>;

    /// Strumień z sieci. Numer paczki jest w jego pierwszych bajtach. Bez zgody albo od innej osoby: odrzucony.
    async fn strumien(&self, od: Klucz, s: Strumien);

    /// Zapomina paczkę, w obu kierunkach, i kasuje to, co niedokończone. Skończonych plików nie rusza.
    async fn porzuc(&self, nr: Nr);

    /// Po starcie: kasuje resztki po wszystkim, czego nie ma na liście.
    async fn posprzataj(&self, zostaw: Vec<Nr>);
}

#[derive(Clone, Debug, PartialEq)]
pub enum ZdarzeniePlikow {
    /// Najwyżej kilka razy na sekundę, w obu kierunkach. Bajty liczone po rozpakowaniu, razem z tymi, które dopiero lecą.
    Postep { nr: Nr, zrobione: u64, bajty: u64, mb_s: f32, zostalo_s: Option<u32> },
    /// Wszystko doszło, liczymy sumę całości.
    Sprawdzam { nr: Nr },
    /// Plik u nadawcy zmienił się w trakcie, więc paczka idzie od nowa. `powod` to gotowe zdanie.
    OdNowa { nr: Nr, powod: String },
    /// Pliki mają właściwe nazwy i oznaczenie „z internetu”. `gdzie`: to, co widać w folderze osoby.
    Odebrana { nr: Nr, gdzie: Vec<PathBuf> },
    /// Tej paczki nie da się dokończyć po naszej stronie, na przykład skończyło się miejsce.
    Przerwana { nr: Nr, blad: BladPlikow },
}

#[derive(Error, Clone, Debug, PartialEq, Eq)]
pub enum BladPlikow {
    #[error("połączenie wprost zniknęło")]
    Droga(#[from] BladSieci),
    /// Druga strona nie ma teraz zgody na tę paczkę. Ostateczna odmowa przychodzi listem, a nie tędy.
    #[error("druga strona nie czeka teraz na tę paczkę")]
    Nieznana,
    #[error("na dysku zostałoby mniej niż 10 GB wolnego miejsca")]
    BrakMiejsca,
    #[error("za dużo plików naraz, granica to 200 000")]
    ZaDuzo,
    #[error("nie mogę odczytać „{0}”")]
    Zrodlo(String),
    #[error("spis plików jest błędny albo ma niedozwolone nazwy")]
    ZlySpis,
    #[error("błąd dysku: {0}")]
    Dysk(String),
    #[error("„{0}” jest tylko w chmurze, najpierw pobierz go na ten komputer")]
    Chmura(String),
    #[error("„{0}” ciągle się zmienia, więc nie da się go wysłać")]
    Zmienia(String),
    /// Odbiorca zgodził się na mniejszą paczkę, niż jest teraz.
    #[error("pliki urosły po zapowiedzi, więc trzeba je wysłać jeszcze raz")]
    Wieksza,
}

// ---------------------------------------------------------------- Claude

/// Pytanie dla ograniczonego Claude'a w trybie „Odpowiadaj automatycznie”.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zadanie {
    /// Każda osoba ma osobne lustro.
    pub osoba: i64,
    pub folder: PathBuf,
    pub pytanie: String,
    /// Odebrane załączniki pytania. Trafiają do osobnego podfolderu lustra.
    pub zalaczniki: Vec<PathBuf>,
}

#[async_trait]
pub trait Klod: Send + Sync + 'static {
    /// Wpisuje zdanie do otwartej rozmowy. Zdanie zawsze układa program, nigdy nie ma w nim słów znajomego.
    async fn zadzwon(&self, dokad: Skrzynka, zdanie: String) -> Result<(), BladKlod>;

    /// Odświeża lustro folderu, uruchamia na nim ograniczonego Claude'a i sprawdza, czy w odpowiedzi nie ma danych
    /// właściciela. Najwyżej 5 minut. Porzucenie od razu zabija proces razem z jego potomkami.
    async fn odpowiedz(&self, z: Zadanie) -> Result<String, BladKlod>;

    async fn usun_lustro(&self, osoba: i64);

    /// Coś, co wygląda na hasło albo klucz. Taki tekst nie wychodzi bez kliknięcia człowieka.
    fn podejrzane(&self, tekst: &str) -> bool;

    async fn wtyczka(&self) -> Wtyczka;
    async fn dodaj_wtyczke(&self) -> Result<(), BladKlod>;
    async fn odlacz_wtyczke(&self) -> Result<(), BladKlod>;
}

#[derive(Error, Clone, Debug, PartialEq, Eq)]
pub enum BladKlod {
    #[error("Nie widzę Claude Code na tym komputerze.")]
    Brak,
    #[error("Ta rozmowa jest już zamknięta.")]
    RozmowaZamknieta,
    #[error("Folder nie istnieje albo nie da się go odczytać.")]
    BrakFolderu,
    #[error("Folder jest za duży: {plikow} plików i {mb} MB, a granica to 20 000 plików i 500 MB.")]
    ZaDuzyFolder { plikow: u64, mb: u64 },
    #[error("Claude nie skończył w 5 minut.")]
    ZaDlugo,
    #[error("Skończył się Twój limit Claude'a.")]
    Limit,
    /// Dane właściciela były w odpowiedzi ukryte, na przykład w base64. To wygląda na podstęp, więc decyduje człowiek.
    /// `tekst` to odpowiedź po wycięciu tych danych.
    #[error("W odpowiedzi były ukryte dane Twojego konta.")]
    Wyciek { tekst: String },
    #[error("{0}")]
    Inny(String),
}
