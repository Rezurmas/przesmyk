//! Co idzie przez sieć między dwoma sparowanymi komputerami.
//!
//! Każdy list to jeden dwukierunkowy strumień: tam ramka z [`List`], z powrotem ramka z [`Odbior`].
//! `Odbior` wychodzi dopiero po trwałym zapisie. Ramka to długość (u32, little endian) i JSON. JSON, a nie zapis
//! binarny, bo starsza wersja programu pomija wtedy pola, których nie zna, zamiast się na nich wywrócić.

use serde::{Deserialize, Serialize};

use crate::Nr;

/// Rośnie tylko przy zmianie, której starszy program nie zrozumie.
pub const PROTOKOL: u16 = 1;

pub const ALPN_DOM: &[u8] = b"przesmyk/dom/1";
/// Zapas dla listów: te same dwie osoby, ale wyłącznie przez przekaźnik.
pub const ALPN_ZAPAS: &[u8] = b"przesmyk/zapas/1";
pub const ALPN_DRZWI: &[u8] = b"przesmyk/drzwi/1";

/// Najdłuższy tekst listu, w bajtach UTF-8. Dłuższego nie ucinamy, tylko odmawiamy albo wysyłamy jako plik.
pub const MAX_TEKST: usize = 256 * 1024;
/// Znaki sterujące zajmują w JSON do sześciu bajtów, stąd zapas ponad `MAX_TEKST`.
pub const MAX_RAMKA: usize = 2 * 1024 * 1024;
pub const MAX_ZALACZNIKOW: usize = 50;
/// Tyle numerów mieści jedno wycofanie. Tydzień bez drugiej osoby daje ich najwyżej kilkaset, a każdy zostaje w bazie
/// odbiorcy na zawsze, więc cała ramka pełna numerów to już nie jest uczciwy list.
pub const MAX_WYCOFANYCH: usize = 10_000;

/// Po tylu listach z rzędu bez udziału człowieka wymiana staje i pyta.
pub const DOSC_LISTOW: u32 = 12;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct List {
    pub nr: Nr,
    /// Kolejny numer listu do tej osoby, od 1, osobno w każdą stronę. Służy do ustawienia zaległych po kolei.
    pub kolejny: u64,
    /// Według zegara nadawcy.
    pub utworzony: i64,
    pub tresc: Tresc,
    /// Kiedy koperta przetnie granicę ekranów, według zegara nadawcy. Tylko dla ruchu, doręczenie na to nie czeka.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub przeciecie: Option<i64>,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "r", rename_all = "snake_case")]
pub enum Tresc {
    Pytanie {
        tekst: String,
        #[serde(default)]
        zalaczniki: Vec<Zalacznik>,
        /// Od ostatniego listu tej wymiany po stronie nadawcy odezwał się człowiek.
        #[serde(default)]
        czlowiek: bool,
    },
    Odpowiedz {
        na: Nr,
        tekst: String,
        autor: Autor,
        #[serde(default)]
        czlowiek: bool,
    },
    /// Odpowiedzi nie będzie. Kończy pytanie tak samo jak odpowiedź.
    Odmowa { na: Nr, powod: Odmowa },
    /// Co dzieje się z pytaniem u odbiorcy. Tylko do pokazania, niczego nie kończy.
    Postep { na: Nr, stan: UOdbiorcy },
    /// Listy, które już nie przyjdą. Kto ich nie dostał, przestaje na nie czekać i nie przyjmie spóźnionej kopii.
    Wycofane { ktore: Vec<Nr>, wygasly: bool },
    Paczka(Paczka),
    DecyzjaPaczki { paczka: Nr, decyzja: DecyzjaPaczki },
    /// Odbiorca: paczka jest cała, sprawdzona i ma właściwą nazwę.
    PaczkaCala { paczka: Nr },
    /// Nowszy program przysłał coś, czego ten nie zna. Potwierdzamy odbiór, żeby nadawca nie ponawiał bez końca.
    #[serde(other)]
    Nieznana,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Autor {
    Claude,
    Czlowiek,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Odmowa {
    /// Człowiek nacisnął „Odrzuć”.
    Odrzucone,
    /// Człowiek zakończył wymianę po dwunastu listach.
    Zakonczona,
    /// Przerwane w trakcie: „Zatrzymaj”, błąd albo limit czasu Claude'a, i nikt nie odpowiedział zamiast niego.
    Przerwane,
    #[serde(other)]
    Inna,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum UOdbiorcy {
    CzekaNaZgode,
    CzekaNaRozmowe,
    CzekaNaZalaczniki,
    CzytaClaude,
    /// Program odbiorcy padł w trakcie i nie wiadomo, czy Claude skończył.
    Sprawdz,
    #[serde(other)]
    Inny,
}

/// Plik dołączony do pytania. Same dane idą jako paczka o tym numerze.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Zalacznik {
    pub paczka: Nr,
    pub nazwa: String,
    pub bajty: u64,
}

/// Zapowiedź przesyłki: plik, kilka plików albo folder. Spis nazw idzie dopiero po zgodzie, już strumieniem plików.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Paczka {
    pub nr: Nr,
    /// Do pokazania: nazwa pliku albo folderu.
    pub nazwa: String,
    pub plikow: u64,
    pub bajty: u64,
    /// Numer pytania, do którego należy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub do_pytania: Option<Nr>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum DecyzjaPaczki {
    /// Można wysyłać.
    Przyjeta,
    CzekaNaZgode,
    /// Trzy przesyłki od tej osoby już idą.
    WKolejce,
    Odrzucona,
    BrakMiejsca,
    /// Spis łamie granice (liczba plików, długość) albo ma niedozwolone nazwy.
    ZlySpis,
    #[serde(other)]
    Inna,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Odbior {
    /// Jest w bazie odbiorcy. Powtórka dostaje to samo i niczego nie tworzy.
    Zapisany,
    /// 500 nieodebranych listów albo 50 MB. Nadawca czeka i próbuje później.
    SkrzynkaPelna,
    /// Nie da się przyjąć w ogóle, ponawianie nic nie da: za długi albo nieczytelny.
    ZlyList,
    #[serde(other)]
    Inny,
}

impl List {
    pub fn zakoduj(&self) -> Vec<u8> {
        serde_json::to_vec(self).expect("list zawsze da się zapisać")
    }
    pub fn odkoduj(b: &[u8]) -> Result<Self, BladListu> {
        if b.len() > MAX_RAMKA {
            return Err(BladListu::ZaDlugi);
        }
        let l: Self = serde_json::from_slice(b).map_err(|_| BladListu::Nieczytelny)?;
        match &l.tresc {
            Tresc::Pytanie { tekst, .. } | Tresc::Odpowiedz { tekst, .. } if tekst.len() > MAX_TEKST => Err(BladListu::ZaDlugi),
            Tresc::Pytanie { zalaczniki, .. } if zalaczniki.len() > MAX_ZALACZNIKOW => Err(BladListu::ZaDlugi),
            Tresc::Wycofane { ktore, .. } if ktore.len() > MAX_WYCOFANYCH => Err(BladListu::ZaDlugi),
            _ => Ok(l),
        }
    }
}

#[derive(thiserror::Error, Debug, PartialEq, Eq)]
pub enum BladListu {
    #[error("list jest za długi")]
    ZaDlugi,
    #[error("nie rozumiem tego listu")]
    Nieczytelny,
}

#[cfg(test)]
mod testy {
    use super::*;

    fn pytanie(tekst: &str) -> List {
        List {
            nr: Nr::losowy(),
            kolejny: 1,
            utworzony: 5,
            tresc: Tresc::Pytanie { tekst: tekst.into(), zalaczniki: vec![], czlowiek: true },
            przeciecie: None,
        }
    }

    #[test]
    fn w_obie_strony() {
        for t in [
            pytanie("Zażółć gęślą jaźń \u{0}\u{1}\"\\").tresc,
            Tresc::Odpowiedz { na: Nr::losowy(), tekst: "tak".into(), autor: Autor::Claude, czlowiek: false },
            Tresc::Odmowa { na: Nr::losowy(), powod: Odmowa::Zakonczona },
            Tresc::Postep { na: Nr::losowy(), stan: UOdbiorcy::CzytaClaude },
            Tresc::Wycofane { ktore: vec![Nr::losowy()], wygasly: true },
            Tresc::Paczka(Paczka { nr: Nr::losowy(), nazwa: "a.zip".into(), plikow: 1, bajty: u64::MAX, do_pytania: None }),
            Tresc::DecyzjaPaczki { paczka: Nr::losowy(), decyzja: DecyzjaPaczki::BrakMiejsca },
            Tresc::PaczkaCala { paczka: Nr::losowy() },
        ] {
            let l = List { tresc: t, ..pytanie("") };
            assert_eq!(List::odkoduj(&l.zakoduj()), Ok(l));
        }
    }

    #[test]
    fn najdluzszy_tekst_ze_znakow_sterujacych_miesci_sie_w_ramce() {
        let l = pytanie(&"\u{1}".repeat(MAX_TEKST));
        let b = l.zakoduj();
        assert!(b.len() <= MAX_RAMKA, "{}", b.len());
        assert_eq!(List::odkoduj(&b), Ok(l));
        assert_eq!(List::odkoduj(&pytanie(&"a".repeat(MAX_TEKST + 1)).zakoduj()), Err(BladListu::ZaDlugi));
    }

    #[test]
    fn wycofanie_ma_granice() {
        let l = |ile| List { tresc: Tresc::Wycofane { ktore: vec![Nr([7; 16]); ile], wygasly: true }, ..pytanie("") }.zakoduj();
        assert!(l(MAX_WYCOFANYCH + 1).len() < MAX_RAMKA, "sama ramka tego nie zatrzyma");
        assert!(List::odkoduj(&l(MAX_WYCOFANYCH)).is_ok());
        assert_eq!(List::odkoduj(&l(MAX_WYCOFANYCH + 1)), Err(BladListu::ZaDlugi));
    }

    #[test]
    fn nowszy_program_nie_wywraca_starszego() {
        let n = Nr::losowy();
        let j = format!(r#"{{"nr":"{n}","kolejny":1,"utworzony":2,"nowe_pole":[1],"tresc":{{"r":"cos_nowego","x":1}}}}"#);
        assert_eq!(List::odkoduj(j.as_bytes()).unwrap().tresc, Tresc::Nieznana);
        let j = format!(r#"{{"nr":"{n}","kolejny":1,"utworzony":2,"tresc":{{"r":"odmowa","na":"{n}","powod":"nieznany_powod"}}}}"#);
        assert_eq!(List::odkoduj(j.as_bytes()).unwrap().tresc, Tresc::Odmowa { na: n, powod: Odmowa::Inna });
        assert_eq!(List::odkoduj(b"{"), Err(BladListu::Nieczytelny));
        assert_eq!(List::odkoduj(&[0xff; 100]), Err(BladListu::Nieczytelny));
    }
}
