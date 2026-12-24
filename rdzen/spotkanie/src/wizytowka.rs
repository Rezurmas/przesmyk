//! Wizytówka: czyj klucz i które drzwi kryją się pod kodem. Leży w miejscu, do którego może pisać każdy, kto zna kod.

use std::collections::HashMap;

use wspolne::{
    DOBA_MS, Klucz,
    kod::Kod,
    tozsamosc::{Punkt, Tozsamosc, sprawdz_podpis},
};

use crate::liczydlo::Liczydlo;

const WERSJA: u8 = 1;
const PODPISANE: usize = 1 + 32 + 32 + 8;
pub const DLUGOSC: usize = PODPISANE + 64;
const CEL: &str = "wizytowka";
/// Dla tylu różnych kluczy najwyżej liczymy kod. Każdy serwer oddaje jedną wizytówkę, więc prawdziwa się mieści.
const KANDYDATOW: usize = 5;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wizytowka {
    pub klucz: Klucz,
    pub drzwi: Klucz,
    pub czas: i64,
}

pub fn wypisz(t: &Tozsamosc, teraz: i64) -> Vec<u8> {
    let mut b = vec![WERSJA];
    b.extend(t.klucz().bajty());
    b.extend(t.punkt(Punkt::Drzwi).bajty());
    b.extend(teraz.to_le_bytes());
    let podpis = t.podpisz(CEL, &b);
    b.extend(podpis);
    b
}

/// Same tanie sprawdzenia, bez liczenia kodu.
fn czytaj(b: &[u8], teraz: i64) -> Option<Wizytowka> {
    if b.len() != DLUGOSC || b.first() != Some(&WERSJA) {
        return None;
    }
    let (tresc, podpis) = b.split_at(PODPISANE);
    let klucz = |od: usize| Some(Klucz(tresc.get(od..od + 32)?.try_into().ok()?));
    let w = Wizytowka { klucz: klucz(1)?, drzwi: klucz(33)?, czas: i64::from_le_bytes(tresc.get(65..)?.try_into().ok()?) };
    // Zegary bywają przestawione, ale wizytówka z przyszłości wygrywałaby z każdą prawdziwą
    (w.czas <= teraz.saturating_add(DOBA_MS) && sprawdz_podpis(&w.klucz, CEL, tresc, podpis)).then_some(w)
}

pub async fn wybierz(odczytane: &[Vec<u8>], kod: Kod, l: &Liczydlo, teraz: i64) -> Option<Wizytowka> {
    let mut osoby: HashMap<[u8; 32], Wizytowka> = HashMap::new();
    for w in odczytane.iter().filter_map(|b| czytaj(b, teraz)) {
        let o = osoby.entry(*w.klucz.bajty()).or_insert(w);
        if w.czas > o.czas {
            *o = w;
        }
    }
    let mut lista: Vec<_> = osoby.into_values().collect();
    lista.sort_by_key(|w| std::cmp::Reverse(w.czas));
    for w in lista.into_iter().take(KANDYDATOW) {
        if l.kod(&w.klucz).await == Some(kod) {
            return Some(w);
        }
    }
    None
}
