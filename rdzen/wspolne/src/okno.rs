//! Co widzi okno programu i co może zlecić. Okno niczego nie wylicza i niczego nie pamięta poza tym, co ma na ekranie:
//! po każdej zmianie dostaje cały [`StanOkna`], a decyzje odsyła jako [`Polecenie`].
//!
//! Trzy okna i ich prawa:
//! - `glowne`: wszystkie polecenia,
//! - `karta`: tylko [`ZKarty`], czyli decyzja w sprawie, którą właśnie pokazuje,
//! - `przejscie`: nic. Dostaje [`Ruch`] i tylko rysuje.

use serde::{Deserialize, Serialize};

use crate::Nr;

// ---------------------------------------------------------------- stan

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct StanOkna {
    /// Rośnie z każdą zmianą. Okno pomija stan starszy niż ten, który już ma.
    pub numer: u64,
    /// Wersja programu, na przykład „0.1.0”.
    pub program: String,
    pub moj_kod: String,
    /// Jest internet, czyli działa choć jeden przekaźnik.
    pub siec: bool,
    /// Wstrzymane wszystkie połączenia.
    pub pauza: bool,
    /// Przyjmujemy pukanie nowych osób.
    pub nowi: bool,
    pub wtyczka: Wtyczka,
    /// Program startuje razem z Windows.
    pub autostart: bool,
    pub rozmowy: Vec<OtwartaRozmowa>,
    pub dokad: Dokad,
    pub ludzie: Vec<Czlowiek>,
    /// Najnowsze pierwsze. Kropka przy zegarze świeci, gdy lista nie jest pusta.
    pub czeka: Vec<Sprawa>,
    pub laczenie: Option<Laczenie>,
    /// Dotyczy całego programu: zapora, brak miejsca, limit Claude'a. Zwykle puste.
    pub klopot: Option<Klopot>,
    pub limity: Limity,
}

/// Ile pytań dziennie wolno zadać Claude'owi w trybie „Odpowiadaj automatycznie”.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limity {
    /// Od jednej osoby na godzinę.
    pub na_godzine: u32,
    /// Od wszystkich na dobę.
    pub na_dobe: u32,
}

impl Default for Limity {
    fn default() -> Self {
        Self { na_godzine: 20, na_dobe: 200 }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Wtyczka {
    /// Claude Code zna Przesmyk.
    Jest,
    /// Claude Code jest, wtyczki nie ma.
    Pytaj,
    /// Na tym komputerze nie widać Claude Code.
    Brak,
    /// Trwa dodawanie albo odłączanie.
    Trwa,
}

#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct OtwartaRozmowa {
    pub id: String,
    /// Nazwa folderu, a przy dwóch rozmowach w tym samym folderze z dopiskiem, na przykład „sklep (2)”.
    pub nazwa: String,
    /// Sama nazwa folderu, bez ścieżki.
    pub folder: String,
}

/// Dokąd trafiają nowe pytania w trybie „Pytaj mnie za każdym razem”.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq, Default)]
#[serde(tag = "gdzie", rename_all = "snake_case")]
pub enum Dokad {
    /// Do tej, w której ostatnio pisał człowiek.
    #[default]
    Ostatnia,
    Rozmowa {
        id: String,
    },
    /// Czekają na człowieka, bez proponowania rozmowy.
    Ja,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Czlowiek {
    pub id: i64,
    pub imie: String,
    pub kod: String,
    pub lacznosc: Lacznosc,
    /// Wstrzymany osobno, niezależnie od `pauza`.
    pub stop: bool,
    pub tryb: Tryb,
    /// Nazwa folderu dla trybu automatycznego, bez ścieżki.
    pub folder: Option<String>,
    /// Mój Claude od razu czyta odpowiedzi od tej osoby.
    pub czyta: bool,
    /// Pliki do 5 GB na dobę wchodzą bez pytania.
    pub wpuszcza: bool,
    pub strona: Strona,
    pub kolejka: Vec<WDrodze>,
    pub droga: Option<Droga>,
    /// Ręczny limit wysyłania w Mb/s.
    pub limit_mbit: Option<u32>,
    /// Plik, który do tej osoby nie dotrze albo idzie od nowa. Zwykle puste.
    pub klopot: Option<Klopot>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Lacznosc {
    Polaczono,
    Poza,
    Wstrzymano,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Tryb {
    /// Pytaj mnie za każdym razem.
    #[default]
    Ja,
    /// Odpowiadaj automatycznie.
    Sam,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Strona {
    #[default]
    Prawa,
    Lewa,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Droga {
    /// Fałsz: listy idą przez przekaźnik, a pliki czekają na bezpośrednie połączenie.
    pub wprost: bool,
    pub ms: u32,
    /// Ostatnia zmierzona prędkość wysyłania.
    pub mb_s: Option<f32>,
    /// Co można zrobić, gdy nie ma drogi wprost, na przykład otworzyć port w routerze. Gotowe zdanie.
    pub rada: Option<String>,
}

/// List albo paczka plików, która jeszcze nie doszła. W obie strony.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct WDrodze {
    pub nr: Nr,
    pub co: CoIdzie,
    pub kierunek: Kierunek,
    /// Nazwa pliku albo folderu. Przy liście pusta.
    pub nazwa: String,
    pub bajty: u64,
    pub zrobione: u64,
    pub mb_s: Option<f32>,
    pub zostalo_s: Option<u32>,
    pub stan: StanDrogi,
    /// Kiedy powstał, milisekundy od 1970.
    pub kiedy: i64,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CoIdzie {
    List,
    Plik,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kierunek {
    Do,
    Od,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum StanDrogi {
    /// Druga osoba jest poza zasięgiem.
    CzekaNaOsobe,
    /// Osoba jest, ale tylko przez przekaźnik. „Pliki czekają na bezpośrednie połączenie”.
    CzekaNaDroge,
    /// Druga osoba musi się zgodzić.
    CzekaNaZgode,
    WKolejce,
    Leci,
    Sprawdza,
    /// U drugiej osoby brakuje miejsca albo skrzynka jest pełna.
    BrakMiejsca,
}

/// Coś czeka na człowieka. Jeden wygląd dla wszystkiego: od kogo, treść i najwyżej trzy przyciski.
#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Sprawa {
    pub id: i64,
    pub typ: TypSprawy,
    /// Puste przy pukaniu nieznajomego.
    pub osoba: Option<i64>,
    pub imie: String,
    pub kod: String,
    /// Milisekundy od 1970.
    pub kiedy: i64,
    pub tekst: String,
    /// Dopisek pod treścią, gotowe zdanie.
    pub pod: Option<String>,
    /// Przy pytaniu: rozmowa, która je dostanie po „Oddaj Claude'owi”.
    pub rozmowa: Option<String>,
    pub zalaczniki: Vec<ZalacznikSprawy>,
    /// Zanim wszystkie załączniki dojdą, pytania nie da się oddać.
    pub gotowa: bool,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct ZalacznikSprawy {
    pub nazwa: String,
    pub bajty: u64,
    pub jest: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum TypSprawy {
    /// Tak: Oddaj Claude'owi. Nie: Odrzuć. Odpisz: własna odpowiedź.
    Pytanie,
    /// Tak: Oddaj Claude'owi. Nie: Odrzuć.
    Odpowiedz,
    /// Plik do odebrania. Tak: Odbierz. Nie: Odrzuć.
    Plik,
    /// 12 listów bez udziału człowieka. Tak: Niech piszą dalej. Nie: Zakończ wymianę.
    Dosc,
    /// Nie wiadomo, czy Claude skończył. Tak: Zapytaj jeszcze raz. Nie: Zostaw.
    Sprawdz,
    /// List nie doszedł przez 7 dni. Tak: Wyślij jeszcze raz. Nie: Usuń.
    Wygasl,
    /// Claude chce wysłać coś, na co potrzeba zgody: po przeczytaniu cudzego listu długi tekst, plik albo coś jak hasło,
    /// a także plik spoza folderu rozmowy. Tak: Wyślij. Nie: Nie wysyłaj.
    Wyslac,
    /// Druga osoba nie przyjęła załącznika pytania. Tak: Wyślij bez pliku. Nie: Wycofaj pytanie.
    BezPliku,
    /// Ktoś nowy wpisał Twój kod. Tak: Otwórz. Nie: Nie teraz. Znika samo po minucie.
    Pukanie,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Laczenie {
    pub etap: Etap,
    /// Kod drugiej osoby.
    pub kod: String,
    /// Proponowane imię, na początku dwa słowa kodu.
    pub imie: String,
    /// Z tego tekstu rysuje się wspólna wycinanka. Taki sam po obu stronach.
    pub wspolny: Option<String>,
    pub slowa: Option<[String; 3]>,
    /// Lewy ścieg: moje potwierdzenie.
    pub moje: bool,
    /// Prawy ścieg: potwierdzenie drugiej osoby.
    pub jej: bool,
    pub powod: Option<PowodKonca>,
    pub tryb: Tryb,
    pub folder: Option<String>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Etap {
    /// Liczymy kod i szukamy komputera.
    Szukam,
    Puka,
    Parowanie,
    Stop,
    Imie,
    Tryb,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PowodKonca {
    /// Znaki się różniły albo druga osoba tak uznała.
    Rozne,
    /// Nie widać takiego komputera.
    Niema,
    /// Nikt nie otworzył. Tak samo wygląda „Nie teraz” i wyłączone przyjmowanie nowych.
    Cisza,
    /// Trzy próby na 10 minut.
    Limit,
    /// Połączenie padło w trakcie porównywania.
    Zerwane,
}

/// Jedno zdanie o czymś, co nie działa.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
pub struct Klopot {
    pub tekst: String,
    /// Bez osoby to kłopot całego programu.
    pub osoba: Option<i64>,
    /// Napis na przycisku, gdy da się coś zrobić z okna.
    pub przycisk: Option<String>,
    /// Oddawane z powrotem w `Polecenie::Klopot`.
    pub id: String,
}

impl Klopot {
    /// Zniknie sam, gdy minie jego powód.
    pub fn programu(id: &str, tekst: String) -> Self {
        Self { tekst, osoba: None, przycisk: None, id: id.into() }
    }

    /// Sam nie zniknie, więc człowiek ma czym go zamknąć.
    pub fn do_zamkniecia(id: String, osoba: Option<i64>, tekst: String) -> Self {
        Self { tekst, osoba, przycisk: Some("Rozumiem".into()), id }
    }
}

// ---------------------------------------------------------------- polecenia

#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "co", rename_all = "snake_case")]
pub enum Polecenie {
    /// Kod albo pełne zaproszenie. Gdy to ktoś z listy, wynik ma `osoba`.
    Polacz { wpis: String },
    ZapukajJeszczeRaz,
    PrzerwijLaczenie,
    Zgadza,
    RozniSie,
    /// `zastap`: to ta sama osoba na innym komputerze, stary kontakt znika.
    Nazwij { imie: String, zastap: bool },
    /// Koniec pierwszego spotkania.
    WybierzTryb { tryb: Tryb },

    Tryb { osoba: i64, tryb: Tryb },
    /// Otwiera systemowe okno wyboru. Bez osoby: folder dla kogoś, kogo właśnie poznajemy.
    WybierzFolder { osoba: Option<i64> },
    Czyta { osoba: i64, tak: bool },
    Wpuszcza { osoba: i64, tak: bool },
    Strona { osoba: i64, strona: Strona },
    Wstrzymaj { osoba: i64, tak: bool },
    LimitMbit { osoba: i64, mbit: Option<u32> },
    /// Bieżący plik leci pełną prędkością, kosztem szybkości listów.
    PelnaPredkosc { osoba: i64 },
    Usun { osoba: i64 },
    /// Systemowe okno wyboru plików (`folder`: wyboru folderu) i wysłanie.
    WyslijPlik { osoba: i64, folder: bool },
    /// Otwiera folder z plikami od tej osoby.
    Odebrane { osoba: i64 },
    Wycofaj { nr: Nr },

    Tak { sprawa: i64 },
    Nie { sprawa: i64 },
    Odpisz { sprawa: i64, tekst: String },
    OddajRozmowie { sprawa: i64, rozmowa: String },
    /// Do której rozmowy trafi to jedno pytanie.
    RozmowaSprawy { sprawa: i64, rozmowa: String },
    Dokad { dokad: Dokad },

    WstrzymajWszystko { tak: bool },
    Nowi { tak: bool },
    Autostart { tak: bool },
    DodajWtyczke,
    OdlaczWtyczke,
    SzukajClaude,
    KopiujKod,
    KopiujZaproszenie,
    Klopot { id: String },
    Limity { limity: Limity },
    /// Kasuje treść zakończonych listów. Zostają same numery, żeby stara powtórka nie wróciła jako nowy list.
    SkasujHistorie,
    /// Prosi router o otwarcie portu. Gdy nie odpowie, wynik ma krótką instrukcję ręczną.
    OtworzPort,
    UkryjOkno,
    Zakoncz,
}

/// Jedyne, co wolno karcie przy brzegu ekranu.
#[derive(Deserialize, Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "co", rename_all = "snake_case")]
pub enum ZKarty {
    Tak { sprawa: i64 },
    Nie { sprawa: i64 },
    /// Otwiera główne okno na tej sprawie, z polem do pisania przy `odpisz`.
    Pokaz { sprawa: i64, odpisz: bool },
    RozmowaSprawy { sprawa: i64, rozmowa: String },
    /// Przerywa ograniczonego Claude'a, który właśnie odpowiada.
    Zatrzymaj { nr: Nr },
    /// Myszka jest nad kartą, więc nie chowaj jej.
    Trzymaj { tak: bool },
    Schowaj,
}

/// Co okno pokazuje po poleceniu.
#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Wynik {
    /// Krótki komunikat, staje na chwilę w miejscu nazwy programu.
    pub info: Option<String>,
    /// Kłopot do pokazania przy polu, którego dotyczy.
    pub blad: Option<String>,
    /// Przejdź do tej osoby.
    pub osoba: Option<i64>,
}

// ---------------------------------------------------------------- przejście przy brzegu ekranu

/// Zlecenie dla okna z animacją. Doręczenie listu nigdy na nie nie czeka.
#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(tag = "co", rename_all = "snake_case")]
pub enum Ruch {
    /// Koperta przelatuje. `Od`: wpada do nas i rozkłada się w kartę. `Do`: składa się i wylatuje.
    List {
        kierunek: Kierunek,
        tempo: Tempo,
        strona: Strona,
        /// Kod osoby po drugiej stronie: jej kolory ma wnętrze przejścia.
        kod: String,
        /// Pieczęć na kopercie, czyli kod nadawcy.
        pieczec: String,
        karta: Karta,
        /// Za tyle milisekund koperta ma przeciąć granicę. Zero albo mniej: graj krótszą wersję od razu.
        za_ms: i32,
    },
    /// Druga strona myśli: przejście zostaje uchylone, dopóki nie przyjdzie `Domknij`.
    Uchyl { strona: Strona, kod: String },
    Domknij,
    /// Koperta tkwi w szparze, bo druga osoba jest poza zasięgiem.
    Utknal { strona: Strona, kod: String, pieczec: String },
    /// Kartka wysuwa się tyle, ile już doszło (0 do 1). Jedynka znaczy, że plik jest cały i sprawdzony.
    /// Naraz idzie kilka paczek, a kartka jest jedna, więc po `nr` poznaje swoją.
    Plik { nr: Nr, kierunek: Kierunek, strona: Strona, kod: String, nazwa: String, bajty: u64, czesc: f32, napis: String },
    Puka { strona: Strona, kod: String, karta: Karta },
    /// Rozłożona karta zmieniła treść, na przykład Claude zaczął czytać pytanie.
    Podmien { karta: Karta },
    Schowaj,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Tempo {
    /// Pierwszy list po ciszy, 1280 ms.
    Pelne,
    /// Zwykły list, 1130 ms.
    Zwykle,
    /// Szybka wymiana: samo mrugnięcie, 260 ms.
    Mrugniecie,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Karta {
    /// Kod drugiej osoby, czyli jej wycinanka i kolory.
    pub kod: String,
    pub strona: Strona,
    /// Imię albo „Do: ” i imię.
    pub od: String,
    /// „pytanie od Claude'a”.
    pub pod: String,
    pub tekst: String,
    /// „Czyta folder sklep”.
    pub stan: String,
    /// Bez przycisków karta przepuszcza kliknięcia i znika sama.
    pub przyciski: Vec<PrzyciskKarty>,
    /// Rozmowy do wyboru przy pytaniu.
    pub rozmowy: Vec<OtwartaRozmowa>,
    pub rozmowa: Option<String>,
    /// „Jeszcze 2 czekają”.
    pub jeszcze: u32,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PrzyciskKarty {
    pub napis: String,
    pub polecenie: ZKarty,
}

/// Najdłuższa nazwa z [`nazwa_pliku`]. Mniej niż 120 z wersji 0.1.1, po tym poznajemy nazwy przycięte po staremu.
pub const NAZWA_NA_KARCIE: usize = 60;

/// Cudza nazwa pliku tak, jak widzi ją człowiek na karcie: jeden człon ścieżki, z którym Windows sobie poradzi.
/// Długa traci środek, bo końcówka mówi, co to za plik. Mieści się w niej też „ i 5 innych”.
/// Silnik pokazuje nią zapowiedź, a moduł plików sprawdza nią spis, więc obie strony muszą liczyć tak samo.
pub fn nazwa_pliku(wpis: &str) -> String {
    const TYL: usize = 30;
    let cala = bez_pulapek(wpis, usize::MAX);
    let z: Vec<char> = cala.chars().collect();
    if z.len() <= NAZWA_NA_KARCIE {
        return cala;
    }
    z[..NAZWA_NA_KARCIE - TYL - 1].iter().chain(&['…']).chain(&z[z.len() - TYL..]).collect()
}

/// Tak przycinała nazwy wersja 0.1.1. Potrzebne tylko zgodom, które zapisała w bazie.
pub fn nazwa_0_1_1(wpis: &str) -> String {
    bez_pulapek(wpis, 120)
}

fn bez_pulapek(wpis: &str, znakow: usize) -> String {
    let niewidoczny = |c: &char| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}');
    let t: String = wpis
        .chars()
        .filter(|c| !c.is_control() && !niewidoczny(c))
        .map(|c| if matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') { '_' } else { c })
        .take(znakow)
        .collect();
    let t = t.trim().trim_end_matches(['.', ' ']);
    let rdzen = t.split('.').next().unwrap_or_default().trim_end().to_ascii_uppercase();
    let zastrzezona = matches!(&*rdzen, "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$")
        || (rdzen.starts_with("COM") || rdzen.starts_with("LPT")) && rdzen.chars().count() == 4;
    match t {
        "" => "bez nazwy".to_owned(),
        t if zastrzezona => format!("_{t}"),
        t => t.to_owned(),
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn polecenia_maja_staly_zapis() {
        for (j, p) in [
            (r#"{"co":"polacz","wpis":"Nocna Wydra 1193"}"#, Polecenie::Polacz { wpis: "Nocna Wydra 1193".into() }),
            (r#"{"co":"zgadza"}"#, Polecenie::Zgadza),
            (r#"{"co":"tryb","osoba":3,"tryb":"sam"}"#, Polecenie::Tryb { osoba: 3, tryb: Tryb::Sam }),
            (r#"{"co":"dokad","dokad":{"gdzie":"rozmowa","id":"x"}}"#, Polecenie::Dokad { dokad: Dokad::Rozmowa { id: "x".into() } }),
            (r#"{"co":"wybierz_folder","osoba":null}"#, Polecenie::WybierzFolder { osoba: None }),
        ] {
            assert_eq!(serde_json::from_str::<Polecenie>(j).unwrap(), p, "{j}");
        }
        assert!(serde_json::from_str::<ZKarty>(r#"{"co":"tryb","osoba":3,"tryb":"sam"}"#).is_err(), "karta nie może zmienić zgód");
        assert!(serde_json::from_str::<ZKarty>(r#"{"co":"wybierz_folder","osoba":1}"#).is_err());
    }
}
