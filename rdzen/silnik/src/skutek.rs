//! Co ma się stać po trwałym zapisie.

use std::{path::PathBuf, time::Duration};

use bytes::Bytes;
use tokio::sync::oneshot;
use wspolne::{
    Klucz, Nr,
    okno::{Karta, Kierunek, Klopot, Ruch, Wynik},
    protokol::{DecyzjaPaczki, Odbior, Paczka},
    rura::Odpowiedz,
    styki::{Predkosc, Zadanie},
};

use crate::DoSystemu;

pub enum Skutek {
    /// Dopiero teraz nadawca dowiaduje się, że list jest zapisany.
    Potwierdz(oneshot::Sender<Option<Bytes>>, Odbior),
    /// Wyślij, co czeka dla tej osoby.
    Rusz(i64),
    /// Zmieniła się lista znajomych albo wstrzymania.
    Osoby,
    Predkosc(Klucz, Predkosc),
    Dzwonek(String),
    /// Rozmowa odczytała to, na co dzwoniliśmy, więc następny list może znowu zadzwonić.
    Odczytane(String),
    OdpowiedzZaczepu(oneshot::Sender<Odpowiedz>, Option<String>),
    /// Wynik narzędzia. `oddaje`: pytania, które uznamy za przeczytane, gdy Claude Code potwierdzi odbiór.
    Narzedzie { id: u64, tekst: String, blad: bool, oddaje: Vec<i64> },
    /// Narzędzie czeka na zakończenie tego pytania, najdłużej minutę.
    CzekajNarzedziem { id: u64, pytanie: Nr, sesja: String },
    Claude { pytanie: i64, nr: Nr, osoba: i64, zadanie: Zadanie },
    ZatrzymajClaude,
    /// Zajrzyj do kolejki ograniczonego Claude'a.
    Automat,
    Spisz { nr: Nr, zrodla: Vec<PathBuf> },
    Przyjmij { od: Klucz, co: Paczka, cel: PathBuf },
    WyslijPaczke { nr: Nr, komu: Klucz },
    PorzucPaczke(Nr),
    UsunLustro(i64),
    Ruch(Ruch),
    /// Koperta przelatuje. `przeciecie` według zegara nadawcy, `sprawa`: rozłożona karta ma o niej przyciski.
    Przelot { osoba: i64, kierunek: Kierunek, karta: Karta, przeciecie: Option<i64>, sprawa: Option<i64> },
    /// Nowa sprawa, która nie przyleciała z listem.
    Sprawa(i64),
    /// Co druga strona powiedziała o naszej paczce.
    Decyzja(Nr, u64, DecyzjaPaczki),
    System(DoSystemu),
    Klopot(Klopot),
    Budzik(Duration, Budzik),
    Wynik(oneshot::Sender<Wynik>, Wynik),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Budzik {
    Narzedzie(u64),
    Ponow(i64),
    Wygasanie,
    Karta(u64),
    Dzwonek(String),
    /// Rozmowa jest zajęta, więc cudze pytanie poczeka.
    DzwonekPozniej(String),
    Paczka(Nr),
    Pukanie(i64),
}
