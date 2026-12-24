//! Kod „Miedziany Borsuk 4827”. To adres, a nie hasło: wpuszcza dopiero porównanie znaku przez dwoje ludzi.
//!
//! Listy słów i sposób liczenia są częścią protokołu. Po pierwszym wydaniu nie wolno ich zmieniać,
//! bo każdy obudziłby się z nowym kodem. Pilnuje tego test `wzorzec`.

use std::{collections::HashMap, fmt, sync::LazyLock};

use argon2::{Algorithm, Argon2, Params, Version};
use data_encoding::BASE32_NOPAD;
use serde::Serialize;
use thiserror::Error;

use crate::Klucz;

pub const WERSJA_SLOW: u8 = 1;
const PRZYMIOTNIKOW: usize = 512;
const ZWIERZAT: usize = 256;
const SLOW: usize = 2048;
const LICZB: u32 = 10_000;
/// Ponad miliard kodów.
pub const KODOW: u64 = PRZYMIOTNIKOW as u64 * ZWIERZAT as u64 * LICZB as u64;

const ARGON_KIB: u32 = 256 * 1024;
const ARGON_PRZEBIEGI: u32 = 3;

struct Slownik {
    /// Rodzaj męski, żeński, nijaki.
    przymiotniki: Vec<[&'static str; 3]>,
    /// Nazwa i który z trzech rodzajów.
    zwierzeta: Vec<(&'static str, usize)>,
    slowa: Vec<&'static str>,
    nr_przymiotnika: HashMap<String, u16>,
    nr_zwierzecia: HashMap<String, u16>,
}

static SLOWNIK: LazyLock<Slownik> = LazyLock::new(|| {
    let przymiotniki: Vec<[&str; 3]> = include_str!("../slowa/przymiotniki.txt")
        .lines()
        .map(|l| {
            let mut f = l.split(' ');
            std::array::from_fn(|_| f.next().expect("przymiotnik ma trzy formy"))
        })
        .collect();
    let zwierzeta: Vec<(&str, usize)> = include_str!("../slowa/zwierzeta.txt")
        .lines()
        .map(|l| {
            let (n, r) = l.split_once(' ').expect("zwierzę ma rodzaj");
            (n, "mzn".find(r).expect("rodzaj to m, z albo n"))
        })
        .collect();
    let slowa: Vec<&str> = include_str!("../slowa/slowa.txt").lines().collect();
    assert!(przymiotniki.len() == PRZYMIOTNIKOW && zwierzeta.len() == ZWIERZAT && slowa.len() == SLOW, "zła długość listy słów");
    let nr_przymiotnika =
        przymiotniki.iter().enumerate().flat_map(|(i, f)| f.iter().map(move |s| (bez_ogonkow(s), i as u16))).collect();
    let nr_zwierzecia = zwierzeta.iter().enumerate().map(|(i, z)| (bez_ogonkow(z.0), i as u16)).collect();
    Slownik { przymiotniki, zwierzeta, slowa, nr_przymiotnika, nr_zwierzecia }
});

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Kod {
    przymiotnik: u16,
    zwierze: u16,
    cyfry: u16,
}

#[derive(Error, Debug, PartialEq, Eq)]
pub enum BladKodu {
    #[error("Kod to dwa słowa i cztery cyfry, na przykład Nocna Wydra 1193.")]
    ZlyZapis,
    #[error("Nie ma takiego słowa: {0}.")]
    ObceSlowo(String),
    #[error("Zaproszenie jest niepełne albo przekręcone. Skopiuj je jeszcze raz w całości.")]
    ZleZaproszenie,
}

impl Kod {
    /// Celowo ciężkie: 256 MB pamięci i około sekundy, żeby nikt nie szukał hurtem klucza do cudzego kodu.
    /// Nie wołać z wątku, który obsługuje sieć albo okno.
    pub fn z_klucza(k: &Klucz) -> Self {
        let p = Params::new(ARGON_KIB, ARGON_PRZEBIEGI, 1, Some(8)).expect("stałe parametry są dobre");
        let mut w = [0u8; 8];
        Argon2::new(Algorithm::Argon2id, Version::V0x13, p)
            .hash_password_into(k.bajty(), b"przesmyk/kod/1", &mut w)
            .expect("stałe parametry są dobre");
        Self::z_liczby(u64::from_le_bytes(w))
    }

    fn z_liczby(n: u64) -> Self {
        let n = n % KODOW;
        let (reszta, cyfry) = (n / LICZB as u64, (n % LICZB as u64) as u16);
        Self { przymiotnik: (reszta / ZWIERZAT as u64) as u16, zwierze: (reszta % ZWIERZAT as u64) as u16, cyfry }
    }

    /// Przyjmuje to, co człowiek wpisze: bez ogonków, małymi, z kreskami, w złym rodzaju albo z cyframi przy słowie.
    pub fn czytaj(wpis: &str) -> Result<Self, BladKodu> {
        let cz = kawalki(wpis);
        let [a, b, c] = &cz[..] else { return Err(BladKodu::ZlyZapis) };
        if c.len() != 4 || !c.bytes().all(|x| x.is_ascii_digit()) {
            return Err(BladKodu::ZlyZapis);
        }
        let s = &*SLOWNIK;
        let przymiotnik = *s.nr_przymiotnika.get(a).ok_or_else(|| BladKodu::ObceSlowo(a.clone()))?;
        let zwierze = *s.nr_zwierzecia.get(b).ok_or_else(|| BladKodu::ObceSlowo(b.clone()))?;
        Ok(Self { przymiotnik, zwierze, cyfry: c.parse().map_err(|_| BladKodu::ZlyZapis)? })
    }

    /// Same słowa, bez cyfr: „Miedziany Borsuk”. Tak nazywa się kontakt, zanim dostanie imię.
    pub fn slowa(&self) -> String {
        let s = &*SLOWNIK;
        let (z, rodzaj) = s.zwierzeta[self.zwierze as usize];
        format!("{} {}", duza(s.przymiotniki[self.przymiotnik as usize][rodzaj]), duza(z))
    }

    /// Ziarno klucza, pod którym leży wizytówka. Zna je każdy, kto zna kod, więc wizytówkę trzeba sprawdzić.
    pub fn miejsce_spotkania(&self) -> [u8; 32] {
        let mut h = blake3::Hasher::new_derive_key("przesmyk 2026-12 miejsce spotkania v1");
        h.update(&[WERSJA_SLOW]);
        h.update(&self.przymiotnik.to_le_bytes());
        h.update(&self.zwierze.to_le_bytes());
        h.update(&self.cyfry.to_le_bytes());
        *h.finalize().as_bytes()
    }
}

impl fmt::Display for Kod {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {:04}", self.slowa(), self.cyfry)
    }
}

/// Pełne zaproszenie: klucz Przesmyku i klucz „drzwi”. Bez żadnego adresu, więc przeżywa zmianę przekaźnika.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Zaproszenie {
    pub klucz: Klucz,
    pub drzwi: Klucz,
}

impl Zaproszenie {
    const WERSJA: u8 = 1;
    const BAJTOW: usize = 1 + 32 + 32 + 4;

    pub fn czytaj(wpis: &str) -> Result<Self, BladKodu> {
        let t: String = wpis.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
        let b = BASE32_NOPAD.decode(t.as_bytes()).map_err(|_| BladKodu::ZleZaproszenie)?;
        if b.len() != Self::BAJTOW || b[0] != Self::WERSJA || suma(&b[..65]) != b[65..] {
            return Err(BladKodu::ZleZaproszenie);
        }
        let k = |z: usize| Klucz::z_bajtow(&b[z..z + 32]).ok_or(BladKodu::ZleZaproszenie);
        Ok(Self { klucz: k(1)?, drzwi: k(33)? })
    }

    /// Czy to wygląda na zaproszenie, a nie na kod.
    pub fn podobne(wpis: &str) -> bool {
        let t: String = wpis.chars().filter(|c| !c.is_whitespace()).collect();
        t.len() >= 50 && t.bytes().all(|c| c.is_ascii_alphabetic() || (b'2'..=b'7').contains(&c))
    }
}

impl fmt::Display for Zaproszenie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut b = Vec::with_capacity(Self::BAJTOW);
        b.push(Self::WERSJA);
        b.extend_from_slice(self.klucz.bajty());
        b.extend_from_slice(self.drzwi.bajty());
        let s = suma(&b);
        b.extend_from_slice(&s);
        f.write_str(&BASE32_NOPAD.encode(&b).to_ascii_lowercase())
    }
}

fn suma(b: &[u8]) -> [u8; 4] {
    blake3::derive_key("przesmyk 2026-12 suma zaproszenia v1", b)[..4].try_into().expect("cztery bajty")
}

/// Trzy słowa do porównania przez telefon, po 11 bitów z pierwszych pięciu bajtów.
pub fn trzy_slowa(bity: &[u8; 5]) -> [&'static str; 3] {
    let n = bity.iter().fold(0u64, |a, b| a << 8 | *b as u64) >> 7;
    let s = &SLOWNIK.slowa;
    [s[(n >> 22 & 0x7ff) as usize], s[(n >> 11 & 0x7ff) as usize], s[(n & 0x7ff) as usize]]
}

/// Co pokazać pod polem, gdy ktoś pisze kod.
#[derive(Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Podpowiedz {
    /// Cały kod w poprawnym zapisie, gdy niczego nie brakuje.
    pub pelny: Option<String>,
    /// Wklejono pełne zaproszenie. Kod wychodzi z klucza dopiero po ciężkim liczeniu.
    pub zaproszenie: bool,
    /// Gotowe do wstawienia w pole, ze spacją na końcu.
    pub propozycje: Vec<String>,
    /// Oba słowa są, brakuje tylu cyfr.
    pub brakuje_cyfr: u8,
}

const PROPOZYCJI: usize = 6;

pub fn podpowiedz(wpis: &str) -> Podpowiedz {
    let mut p = Podpowiedz::default();
    if Zaproszenie::podobne(wpis) {
        p.zaproszenie = true;
        return p;
    }
    if let Ok(k) = Kod::czytaj(wpis) {
        p.pelny = Some(k.to_string());
        return p;
    }
    let (s, cz) = (&*SLOWNIK, kawalki(wpis));
    let dalej = wpis.ends_with(char::is_whitespace);
    match &cz[..] {
        [] => {}
        // Pierwsze słowo w trakcie pisania: forma, która pasuje do liter, najchętniej męska
        [a] if !(dalej && s.nr_przymiotnika.contains_key(a)) => {
            p.propozycje = s
                .przymiotniki
                .iter()
                .filter_map(|f| f.iter().find(|x| bez_ogonkow(x).starts_with(a.as_str())))
                .take(PROPOZYCJI)
                .map(|x| format!("{} ", duza(x)))
                .collect();
        }
        [a, reszta @ ..] => {
            let Some(&i) = s.nr_przymiotnika.get(a) else { return p };
            let b = reszta.first().map(String::as_str).unwrap_or_default();
            if s.nr_zwierzecia.contains_key(b) && (dalej || reszta.len() > 1) {
                let cyfry = reszta.get(1).map(|c| c.bytes().filter(u8::is_ascii_digit).count()).unwrap_or(0);
                p.brakuje_cyfr = 4u8.saturating_sub(cyfry as u8);
                return p;
            }
            p.propozycje = s
                .zwierzeta
                .iter()
                .filter(|(n, _)| bez_ogonkow(n).starts_with(b))
                .take(PROPOZYCJI)
                .map(|(n, r)| format!("{} {} ", duza(s.przymiotniki[i as usize][*r]), duza(n)))
                .collect();
        }
    }
    p
}

/// Rozbija wpis na słowa bez ogonków, małymi literami. Cyfry przyklejone do słowa liczą się osobno.
fn kawalki(wpis: &str) -> Vec<String> {
    let mut w: Vec<String> = vec![];
    let mut nowy = true;
    let mut cyfra = false;
    for c in bez_ogonkow(wpis).chars() {
        if !c.is_alphanumeric() {
            nowy = true;
            continue;
        }
        if nowy || c.is_ascii_digit() != cyfra {
            w.push(String::new());
        }
        (nowy, cyfra) = (false, c.is_ascii_digit());
        w.last_mut().expect("przed chwilą dodane").push(c);
    }
    w
}

pub fn bez_ogonkow(s: &str) -> String {
    s.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'ą' => 'a',
            'ć' => 'c',
            'ę' => 'e',
            'ł' => 'l',
            'ń' => 'n',
            'ó' => 'o',
            'ś' => 's',
            'ź' | 'ż' => 'z',
            c => c,
        })
        .collect()
}

fn duza(s: &str) -> String {
    let mut z = s.chars();
    z.next().map(|c| c.to_uppercase().chain(z).collect()).unwrap_or_default()
}

#[cfg(test)]
mod testy {
    use rand::Rng;

    use super::*;

    #[test]
    fn listy_maja_dobra_dlugosc_i_nie_myla_sie() {
        let s = &*SLOWNIK;
        assert_eq!(s.nr_zwierzecia.len(), ZWIERZAT, "dwa zwierzęta wyglądają tak samo bez ogonków");
        let form: std::collections::HashSet<_> = s.przymiotniki.iter().flatten().map(|f| bez_ogonkow(f)).collect();
        assert_eq!(form.len(), s.nr_przymiotnika.len());
        for (i, f) in s.przymiotniki.iter().enumerate() {
            for x in f {
                assert_eq!(s.nr_przymiotnika[&bez_ogonkow(x)], i as u16, "forma „{x}” należy do dwóch przymiotników");
            }
        }
        let slowa: std::collections::HashSet<_> = s.slowa.iter().map(|x| bez_ogonkow(x)).collect();
        assert_eq!(slowa.len(), SLOW);
    }

    #[test]
    fn kazdy_kod_da_sie_wpisac() {
        let mut r = rand::rng();
        for _ in 0..20_000 {
            let k = Kod::z_liczby(r.random());
            let t = k.to_string();
            assert_eq!(Kod::czytaj(&t), Ok(k), "{t}");
            assert_eq!(Kod::czytaj(&bez_ogonkow(&t).replace(' ', "-")), Ok(k), "{t}");
            assert_eq!(Kod::czytaj(&format!("  {} ", t.to_uppercase().replace(' ', "   "))), Ok(k), "{t}");
        }
        assert_eq!(Kod::z_liczby(KODOW - 1), Kod { przymiotnik: 511, zwierze: 255, cyfry: 9999 });
        assert_eq!(Kod::z_liczby(KODOW), Kod { przymiotnik: 0, zwierze: 0, cyfry: 0 });
    }

    #[test]
    fn zly_rodzaj_i_cyfry_przy_slowie_nie_przeszkadzaja() {
        let k = Kod::czytaj("Nocna Wydra 1193").unwrap();
        assert_eq!(k.to_string(), "Nocna Wydra 1193");
        for t in ["nocny wydra 1193", "nocna wydra1193", "NOCNE, WYDRA, 1193", "nocna_wydra_1193"] {
            assert_eq!(Kod::czytaj(t), Ok(k), "{t}");
        }
        for t in ["", "nocna", "nocna wydra", "nocna wydra 119", "nocna wydra 11933", "nocna wydra 1193 5", "1193 nocna wydra"] {
            assert_eq!(Kod::czytaj(t), Err(BladKodu::ZlyZapis), "{t}");
        }
        assert_eq!(Kod::czytaj("nocna kanapa 1193"), Err(BladKodu::ObceSlowo("kanapa".into())));
    }

    #[test]
    fn zaproszenie_w_obie_strony_i_przekrecone() {
        let z = Zaproszenie { klucz: Klucz::losowy(), drzwi: Klucz::losowy() };
        let t = z.to_string();
        assert!(Zaproszenie::podobne(&t));
        assert!(!Zaproszenie::podobne("Nocna Wydra 1193"));
        assert_eq!(Zaproszenie::czytaj(&t), Ok(z));
        // Komunikator lubi zawinąć długi tekst i zamienić litery na duże
        assert_eq!(Zaproszenie::czytaj(&format!(" {}\r\n{} ", t[..40].to_uppercase(), &t[40..])), Ok(z));
        for i in 0..t.len() {
            let mut b = t.clone().into_bytes();
            b[i] = if b[i] == b'a' { b'b' } else { b'a' };
            assert!(Zaproszenie::czytaj(std::str::from_utf8(&b).unwrap()).is_err(), "znak {i}");
        }
        assert!(Zaproszenie::czytaj(&t[..t.len() - 1]).is_err());
        assert!(Zaproszenie::czytaj("").is_err());
    }

    #[test]
    fn podpowiedzi() {
        assert_eq!(podpowiedz(""), Podpowiedz::default());
        assert_eq!(podpowiedz("nocna wydra 1193").pelny.as_deref(), Some("Nocna Wydra 1193"));
        let p = podpowiedz("nocna wyd");
        assert!(p.propozycje.contains(&"Nocna Wydra ".to_owned()), "{p:?}");
        // Zwierzę w innym rodzaju niż wpisany przymiotnik dostaje poprawną formę
        assert!(podpowiedz("nocna borsu").propozycje.contains(&"Nocny Borsuk ".to_owned()));
        assert_eq!(podpowiedz("nocna wydra ").brakuje_cyfr, 4);
        assert_eq!(podpowiedz("nocna wydra 11").brakuje_cyfr, 2);
        assert!(podpowiedz("noc").propozycje.iter().any(|x| x == "Nocny "));
        assert!(podpowiedz("xyz").propozycje.is_empty());
        assert!(podpowiedz(&Zaproszenie { klucz: Klucz([1; 32]), drzwi: Klucz([2; 32]) }.to_string()).zaproszenie);
    }

    #[test]
    fn slowa_z_bitow() {
        let s = &SLOWNIK.slowa;
        assert_eq!(trzy_slowa(&[0; 5]), [s[0]; 3]);
        assert_eq!(trzy_slowa(&[0xff; 5]), [s[2047]; 3]);
        // Jeden bit różnicy zmienia dokładnie jedno słowo
        assert_eq!(trzy_slowa(&[0, 0, 0, 0, 0x80]), [s[0], s[0], s[1]]);
        assert_eq!(trzy_slowa(&[0x80, 0, 0, 0, 0]), [s[1024], s[0], s[0]]);
    }

    /// Strażnik protokołu. Gdy ta próba nie przechodzi, każdy obudziłby się z innym kodem, a dwa programy pokazałyby różne
    /// słowa. Wtedy trzeba cofnąć zmianę, a nie poprawiać wartości tutaj.
    #[test]
    fn wzorzec() {
        let s = &*SLOWNIK;
        let mut h = blake3::Hasher::new();
        for x in s.przymiotniki.iter().flatten().chain(s.zwierzeta.iter().map(|(n, _)| n)).chain(&s.slowa) {
            h.update(x.as_bytes()).update(b"\n");
        }
        let kody = [Klucz([1; 32]), Klucz([2; 32]), Klucz([255; 32])].map(|k| Kod::z_klucza(&k).to_string());
        let slowa = [trzy_slowa(&[1, 2, 3, 4, 5]), trzy_slowa(&[250, 17, 99, 180, 33])].map(|s| s.join(" "));
        let miejsce = data_encoding::HEXLOWER.encode(&Kod { przymiotnik: 3, zwierze: 200, cyfry: 7 }.miejsce_spotkania()[..8]);
        let teraz = format!("{} | {} | {} | {miejsce}", &h.finalize().to_hex()[..16], kody.join(", "), slowa.join(", "));
        let wzor = "1d75aba9e6aa0237 | Bajeczny Dzik 2824, Cedrowy Aligator 6358, Twórczy Struś 6885 | \
                    akacja blender sfera, zielnik obuwie wierzba | 23fcc194301c3509";
        assert_eq!(teraz, wzor);
    }

    #[test]
    fn kod_z_klucza_jest_staly() {
        let (a, b) = (Kod::z_klucza(&Klucz([7; 32])), Kod::z_klucza(&Klucz([8; 32])));
        assert_ne!(a, b);
        assert_eq!(a, Kod::z_klucza(&Klucz([7; 32])));
        assert_ne!(a.miejsce_spotkania(), b.miejsce_spotkania());
    }
}
