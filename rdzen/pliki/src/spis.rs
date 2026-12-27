//! Spis paczki: co w niej jest i gdzie w jednym ciągu bajtów leży treść każdego pliku.
//!
//! Foldery są podane przez numer nadrzędnego wpisu, więc odbiorca nigdy nie rozbiera cudzych ścieżek.

use std::{collections::HashMap, fmt, io, path::PathBuf};

use serde::{
    Deserialize, Deserializer, Serialize,
    de::{Error, SeqAccess, Visitor},
};

use crate::{mapa::Suma, nazwy};

pub const MAX_WPISOW: usize = 200_000;
/// Spis po rozpakowaniu.
pub const MAX_SPIS: usize = 32 << 20;
/// Ścieżka wewnątrz paczki, w jednostkach UTF-16.
const MAX_SCIEZKA: usize = 2000;
/// Wszystkie ścieżki razem, też w UTF-16. Krótkie nazwy w głębokich folderach rozrosłyby się w pamięci do gigabajta.
const MAX_RAZEM: usize = 64_000_000;
/// Tyle numerów wolno razem sprawdzić przy powtórzonych nazwach. Uczciwa paczka potrzebuje mniej więcej jednego na wpis.
const MAX_OBROTOW: usize = 10 * MAX_WPISOW;
/// Tyle kawałków mieści się w mapie dla nadawcy. Przy 4 MiB to 64 TB.
pub const MAX_KAWALKOW: u64 = 1 << 24;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Wpis {
    /// Numer wpisu z folderem nadrzędnym, liczony od 1. Zero to wierzch paczki.
    #[serde(rename = "r", default, skip_serializing_if = "zero")]
    pub rodzic: u32,
    #[serde(rename = "n")]
    pub nazwa: String,
    /// Brak: folder.
    #[serde(rename = "b", default, skip_serializing_if = "Option::is_none")]
    pub bajty: Option<u64>,
    /// Data zmiany w jednostkach Windows. Zero: nieznana.
    #[serde(rename = "c", default, skip_serializing_if = "zero")]
    pub czas: u64,
}

fn zero<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct Spis {
    /// Skrót tego, po czym nadawca poznaje swoje pliki. Zmiana treści przy tym samym rozmiarze i dacie też daje nową wersję.
    #[serde(rename = "s")]
    pub stemple: String,
    #[serde(rename = "w", deserialize_with = "z_granica")]
    pub wpisy: Vec<Wpis>,
}

/// Cudzy spis może mieć miliony wpisów po kilka bajtów. Nie warto zajmować na nie pamięci.
fn z_granica<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Wpis>, D::Error> {
    struct Lista;
    impl<'de> Visitor<'de> for Lista {
        type Value = Vec<Wpis>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("lista wpisów")
        }
        fn visit_seq<A: SeqAccess<'de>>(self, mut s: A) -> Result<Self::Value, A::Error> {
            let mut w = vec![];
            while let Some(x) = s.next_element()? {
                if w.len() == MAX_WPISOW {
                    return Err(A::Error::custom("za dużo wpisów"));
                }
                w.push(x);
            }
            Ok(w)
        }
    }
    d.deserialize_seq(Lista)
}

impl Spis {
    pub fn zapis(&self) -> Vec<u8> {
        serde_json::to_vec(self).unwrap_or_default()
    }

    pub fn wczytaj(json: &[u8], wersja: &Suma) -> Option<Self> {
        if json.len() > MAX_SPIS || wersja_spisu(json) != *wersja {
            return None;
        }
        let s: Self = serde_json::from_slice(json).ok()?;
        (!s.wpisy.is_empty()).then_some(s)
    }

    pub fn plikow(&self) -> u64 {
        self.wpisy.iter().filter(|w| w.bajty.is_some()).count() as u64
    }

    /// Suma rozmiarów, a `None` przy przekręconych liczbach.
    pub fn bajty(&self) -> Option<u64> {
        self.wpisy.iter().filter_map(|w| w.bajty).try_fold(0u64, |s, b| s.checked_add(b))
    }

    /// Wpisy z samego wierzchu paczki: to, co odbiorca zobaczy w swoim folderze.
    pub fn wierzch(&self) -> impl Iterator<Item = usize> + '_ {
        self.wpisy.iter().enumerate().filter(|(_, w)| w.rodzic == 0).map(|(i, _)| i)
    }

    /// Bezpieczne ścieżki wewnątrz paczki, po jednej na wpis, albo `None`, gdy uczciwy program by takiego spisu nie zrobił.
    /// Nazwy, które Windows uznałby za tę samą, dostają numer, także różniące się tylko wielkością liter.
    pub fn sciezki(&self) -> Option<Vec<PathBuf>> {
        self.uloz(nazwy::czysta, MAX_OBROTOW)
    }

    /// Wersja 0.1.1 ułożyłaby tu coś pod nazwą, której już nie dajemy.
    pub fn inaczej_niz_0_1_1(&self) -> bool {
        self.wpisy.iter().any(|w| nazwy::czysta(&w.nazwa) != nazwy::oczyszczona(&w.nazwa))
    }

    /// Nazwy z wierzchu takie, jakie układała wersja 0.1.1. Potrzebne tylko paczce, w której to ona skończyła zmianę nazw.
    pub fn wierzch_0_1_1(&self) -> Option<Vec<String>> {
        let s = self.uloz(nazwy::oczyszczona, MAX_OBROTOW)?;
        Some(self.wierzch().filter_map(|i| s[i].to_str().map(str::to_owned)).collect())
    }

    fn uloz(&self, czysta: fn(&str) -> Option<String>, obrotow: usize) -> Option<Vec<PathBuf>> {
        let (mut obroty, mut razem) = (0, 0);
        let mut sciezki: Vec<(PathBuf, usize)> = Vec::with_capacity(self.wpisy.len());
        let mut zajete: HashMap<(u32, String), u32> = HashMap::with_capacity(self.wpisy.len());
        for (i, w) in self.wpisy.iter().enumerate() {
            let rodzic = match w.rodzic {
                0 => None,
                r if (r as usize) <= i && self.wpisy[r as usize - 1].bajty.is_none() => sciezki.get(r as usize - 1),
                _ => return None,
            };
            let czysta = czysta(&w.nazwa)?;
            // Od miejsca, w którym skończyła się poprzednia taka nazwa, inaczej tysiące jednakowych nazw liczyłyby się godzinami
            let klucz = (w.rodzic, nazwy::zlozona(&czysta));
            let mut k = zajete.get(&klucz).copied().unwrap_or(0);
            let nazwa = loop {
                k += 1;
                obroty += 1;
                if obroty > obrotow {
                    return None;
                }
                let n = nazwy::z_numerem(&czysta, k);
                let inna = (w.rodzic, nazwy::zlozona(&n));
                if k == 1 || !zajete.contains_key(&inna) {
                    zajete.entry(inna).or_insert(1);
                    break n;
                }
            };
            zajete.insert(klucz, k);
            let (sciezka, dlugosc) = match rodzic {
                Some((p, d)) => (p.join(&nazwa), d + 1 + nazwa.encode_utf16().count()),
                None => (PathBuf::from(&nazwa), nazwa.encode_utf16().count()),
            };
            razem += dlugosc;
            if dlugosc > MAX_SCIEZKA || razem > MAX_RAZEM {
                return None;
            }
            sciezki.push((sciezka, dlugosc));
        }
        Some(sciezki.into_iter().map(|(p, _)| p).collect())
    }
}

pub fn wersja_spisu(json: &[u8]) -> Suma {
    *blake3::hash(json).as_bytes()
}

pub fn spakuj(json: &[u8]) -> io::Result<Vec<u8>> {
    zstd::bulk::compress(json, 3)
}

/// Bomba, która po rozpakowaniu przekroczyłaby granicę, jest odrzucana, zanim zajmie pamięć.
pub fn rozpakuj(b: &[u8]) -> Option<Vec<u8>> {
    zstd::bulk::Decompressor::new().ok()?.decompress(b, MAX_SPIS).ok()
}

/// Kawałek pliku wewnątrz kawałka paczki.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Czesc {
    pub wpis: usize,
    pub od: u64,
    pub ile: usize,
}

/// Ułożenie treści plików w jednym ciągu bajtów pociętym na równe kawałki.
#[derive(Debug)]
pub struct Uklad {
    /// Numer wpisu, początek w ciągu, długość. Tylko pliki z treścią.
    pliki: Vec<(usize, u64, u64)>,
    pub razem: u64,
    kawalek: u64,
}

impl Uklad {
    pub fn nowy(wpisy: &[Wpis], kawalek: u32) -> Option<Self> {
        let mut razem = 0u64;
        let mut pliki = vec![];
        for (i, w) in wpisy.iter().enumerate() {
            let Some(b) = w.bajty.filter(|b| *b > 0) else { continue };
            pliki.push((i, razem, b));
            razem = razem.checked_add(b)?;
        }
        let kawalek = u64::from(kawalek.max(1));
        (razem.div_ceil(kawalek) <= MAX_KAWALKOW).then_some(Self { pliki, razem, kawalek })
    }

    pub fn kawalkow(&self) -> u32 {
        self.razem.div_ceil(self.kawalek) as u32
    }

    fn zakres(&self, i: u32) -> (u64, u64) {
        let od = (u64::from(i) * self.kawalek).min(self.razem);
        (od, (od + self.kawalek).min(self.razem))
    }

    pub fn dlugosc(&self, i: u32) -> usize {
        let (a, b) = self.zakres(i);
        (b - a) as usize
    }

    /// Długość kawałków, których bity są ustawione.
    pub fn bajty_z(&self, ma: impl Fn(u32) -> bool) -> u64 {
        (0..self.kawalkow()).filter(|i| ma(*i)).map(|i| self.dlugosc(i) as u64).sum()
    }

    pub fn czesci(&self, i: u32) -> impl Iterator<Item = Czesc> + '_ {
        let (a, b) = self.zakres(i);
        let od = self.pliki.partition_point(|(_, p, d)| p + d <= a);
        self.pliki[od..].iter().take_while(move |(_, p, _)| *p < b).map(move |(wpis, p, d)| {
            let (x, y) = (a.max(*p), b.min(p + d));
            Czesc { wpis: *wpis, od: x - p, ile: (y - x) as usize }
        })
    }
}

#[cfg(test)]
pub mod testy {
    use super::*;

    pub fn wpis(rodzic: u32, nazwa: &str, bajty: Option<u64>) -> Wpis {
        Wpis { rodzic, nazwa: nazwa.into(), bajty, czas: 0 }
    }
    fn sciezki(w: Vec<Wpis>) -> Option<Vec<String>> {
        let s = Spis { stemple: String::new(), wpisy: w }.sciezki()?;
        Some(s.iter().map(|p| p.to_string_lossy().replace('\\', "/")).collect())
    }

    #[test]
    fn sciezki_bezpieczne_i_bez_powtorzen() {
        let s = sciezki(vec![
            wpis(0, "Raport.pdf", Some(1)),
            wpis(0, "raport.PDF", Some(1)),
            wpis(0, "raport (2).pdf", Some(1)),
            wpis(0, "raport.pdf", Some(1)),
            wpis(0, "zdjęcia", None),
            wpis(5, "con", None),
            wpis(6, "a:b.", Some(1)),
            wpis(5, "ZDJĘCIA", None),
            wpis(0, "Zdjęcia", Some(3)),
        ]);
        let ma_byc = [
            "Raport.pdf", "raport (2).PDF", "raport (2) (2).pdf", "raport (3).pdf", "zdjęcia", "zdjęcia/_con", "zdjęcia/_con/a_b_",
            "zdjęcia/ZDJĘCIA", "Zdjęcia (2)",
        ];
        assert_eq!(s.unwrap(), ma_byc);
    }

    #[test]
    fn zle_spisy_odrzucone() {
        for w in [
            vec![wpis(1, "a", None)],
            vec![wpis(0, "a", Some(1)), wpis(1, "b", None)],
            vec![wpis(0, "a", None), wpis(3, "b", None), wpis(0, "c", None)],
            vec![wpis(0, "..", None)],
            vec![wpis(0, "a/b", None)],
            vec![wpis(0, "", None)],
            vec![wpis(u32::MAX, "a", None)],
        ] {
            assert_eq!(sciezki(w.clone()), None, "{w:?}");
        }
        let gleboko: Vec<_> = (0..8).map(|i| wpis(i, &"a".repeat(250), None)).collect();
        assert!(sciezki(gleboko[..7].to_vec()).is_some());
        assert_eq!(sciezki(gleboko), None, "ścieżka dłuższa niż 2000 znaków");
    }

    #[test]
    fn tysiace_takich_samych_nazw_w_mig() {
        let t = std::time::Instant::now();
        let mut w = vec![wpis(0, "a (2).txt", Some(0))];
        w.extend((0..100_000).map(|_| wpis(0, "A.txt", Some(0))));
        let s = sciezki(w).unwrap();
        assert_eq!((s[1].as_str(), s[2].as_str(), s[100_000].as_str()), ("A.txt", "A (3).txt", "A (100001).txt"));
        assert!(t.elapsed().as_secs() < 20, "{:?}", t.elapsed());
    }

    /// Pary różnia się tylko końcówka, która ucina dopisek z numerem, więc każda szuka wolnego numeru od poczatku.
    #[test]
    fn dlugie_prawie_jednakowe_nazwy_maja_granice() {
        let ulozy = |par: usize| {
            let wpisy = (0..2 * par).map(|i| wpis(0, &format!("{}{:04}", "a".repeat(251), i / 2), Some(0))).collect();
            Spis { stemple: String::new(), wpisy }.uloz(nazwy::czysta, 5000).is_some()
        };
        assert_eq!((ulozy(50), ulozy(200)), (true, false));
    }

    #[test]
    fn suma_dlugosci_sciezek_ma_granice() {
        let z_plikami = |ile: usize| {
            let foldery = (0..7).map(|i| wpis(i, &"a".repeat(250), None));
            foldery.chain((0..ile).map(|i| wpis(7, &i.to_string(), Some(0)))).collect()
        };
        assert!(sciezki(z_plikami(1000)).is_some());
        assert!(sciezki(z_plikami(40_000)).is_none());
    }

    #[test]
    fn wersja_i_granice_spisu() {
        let s = Spis { stemple: "x".into(), wpisy: vec![wpis(0, "a", Some(5)), wpis(0, "b", None)] };
        let j = s.zapis();
        let v = wersja_spisu(&j);
        assert_eq!(rozpakuj(&spakuj(&j).unwrap()).as_deref(), Some(&j[..]));
        assert_eq!(Spis::wczytaj(&j, &v).as_ref(), Some(&s));
        assert_eq!((s.plikow(), s.bajty()), (1, Some(5)));
        let mut inna = j.clone();
        inna[10] ^= 1;
        assert_eq!(Spis::wczytaj(&inna, &v), None);
        let pusty = Spis { stemple: String::new(), wpisy: vec![] }.zapis();
        assert_eq!(Spis::wczytaj(&pusty, &wersja_spisu(&pusty)), None);
        let tlum = Spis { stemple: String::new(), wpisy: vec![wpis(0, "a", None); MAX_WPISOW + 1] }.zapis();
        assert_eq!(Spis::wczytaj(&tlum, &wersja_spisu(&tlum)), None);
        assert_eq!(rozpakuj(&spakuj(&vec![0; MAX_SPIS + 1]).unwrap()), None, "bomba w spisie");
        let ogromne = Spis { stemple: String::new(), wpisy: vec![wpis(0, "a", Some(u64::MAX)), wpis(0, "b", Some(1))] };
        assert_eq!(ogromne.bajty(), None);
        assert!(Uklad::nowy(&ogromne.wpisy, 4 << 20).is_none());
    }

    #[test]
    fn kawalki_pokrywaja_wszystko_dokladnie_raz() {
        let rozmiary = [0, 5, 1, 10, 3, 0, 7, 20, 2, 0];
        let wpisy: Vec<_> = rozmiary.iter().map(|b| wpis(0, "a", Some(*b))).collect();
        for kawalek in 1..=60 {
            let u = Uklad::nowy(&wpisy, kawalek).unwrap();
            let mut widziane = [0u32; 48];
            let mut suma = 0;
            for i in 0..u.kawalkow() {
                let c: Vec<_> = u.czesci(i).collect();
                assert_eq!(c.iter().map(|c| c.ile).sum::<usize>(), u.dlugosc(i));
                assert!(u.dlugosc(i) > 0 && u.dlugosc(i) <= kawalek as usize);
                for c in c {
                    let start: u64 = rozmiary[..c.wpis].iter().sum();
                    (0..c.ile as u64).for_each(|b| widziane[(start + c.od + b) as usize] += 1);
                    suma += c.ile;
                }
            }
            assert_eq!((suma, widziane.iter().all(|w| *w == 1)), (48, true), "kawałek {kawalek}");
        }
        let pusty = Uklad::nowy(&[wpis(0, "a", Some(0))], 4).unwrap();
        assert_eq!((pusty.kawalkow(), pusty.czesci(0).count(), pusty.dlugosc(0)), (0, 0, 0));
    }
}
