//! Pliki po stronie nadawcy: spisanie, czytanie kawałków i pilnowanie, żeby nikt ich w międzyczasie nie zmienił.

use std::{
    ffi::OsStr,
    fs::{self, File, OpenOptions},
    io,
    os::windows::fs::{FileExt, MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Storage::FileSystem::FILE_FLAG_OPEN_NO_RECALL;
use wspolne::styki::{BladPlikow, Spisane};

use crate::{
    mapa::{Suma, zapisz_trwale},
    nazwy,
    spis::{MAX_SPIS, MAX_WPISOW, Spis, Uklad, Wpis, wersja_spisu},
    windows::{CHMURA, Stempel, doslowna, opis, opis_sciezki},
};

pub struct Zrodlo {
    /// To, co człowiek wskazał, w tej samej kolejności.
    pub zrodla: Vec<PathBuf>,
    /// Ile odbiorca zobaczył w zapowiedzi. Na więcej się nie zgodził.
    pub zapowiedz: Spisane,
    pub spisane: Spisane,
    pub spis: Spis,
    /// Zapis spisu w takiej postaci, w jakiej leci. Z niego liczy się wersja paczki.
    pub json: Vec<u8>,
    pub wersja: Suma,
    pub uklad: Uklad,
    sciezki: Vec<PathBuf>,
    stemple: Vec<Option<Stempel>>,
}

pub enum Odczyt {
    /// Plik wygląda inaczej niż przy spisie. Trzeba spisać od nowa.
    Zmiana(String),
    Blad(BladPlikow),
}

impl From<BladPlikow> for Odczyt {
    fn from(e: BladPlikow) -> Self {
        Self::Blad(e)
    }
}

#[derive(Serialize, Deserialize)]
struct Zapisane {
    zrodla: Vec<String>,
    zapowiedz: (String, u64, u64),
    spisane: (String, u64, u64),
    json: String,
    sciezki: Vec<String>,
    stemple: Vec<Option<(u64, i64, i64, u64)>>,
}

#[derive(Default)]
struct Zbieracz {
    wpisy: Vec<Wpis>,
    sciezki: Vec<PathBuf>,
    stemple: Vec<Option<Stempel>>,
}

/// Czy to plik, którego nikt nie chce dostać: zamek otwartego dokumentu Office'a.
fn zbedny(nazwa: &OsStr) -> bool {
    nazwa.to_string_lossy().starts_with("~$")
}

fn nazwa_zrodla(p: &Path) -> String {
    match p.file_name() {
        Some(n) => n.to_string_lossy().into_owned(),
        None => format!("dysk {}", p.to_string_lossy().chars().find(|z| z.is_alphanumeric()).unwrap_or('?')),
    }
}

impl Zbieracz {
    fn dodaj(&mut self, rodzic: u32, nazwa: String, p: PathBuf, folder: bool, chmura: bool) -> Result<u32, BladPlikow> {
        if chmura && !folder {
            return Err(BladPlikow::Chmura(nazwa));
        }
        let (bajty, czas, stempel) = if folder {
            (None, 0, None)
        } else {
            let o = opis_sciezki(&p).map_err(|_| BladPlikow::Zrodlo(nazwa.clone()))?;
            if o.chmura {
                return Err(BladPlikow::Chmura(nazwa));
            }
            (Some(o.stempel.bajty), o.stempel.zapis.max(0) as u64, Some(o.stempel))
        };
        if self.wpisy.len() >= MAX_WPISOW {
            return Err(BladPlikow::ZaDuzo);
        }
        self.wpisy.push(Wpis { rodzic, nazwa, bajty, czas });
        self.sciezki.push(p);
        self.stemple.push(stempel);
        Ok(self.wpisy.len() as u32)
    }

    fn folder(&mut self, numer: u32, p: &Path, nazwa: &str) -> Result<Vec<(u32, PathBuf, String)>, BladPlikow> {
        let zrodlo = |_| BladPlikow::Zrodlo(nazwa.to_owned());
        let mut wpisy = fs::read_dir(p).map_err(zrodlo)?.collect::<io::Result<Vec<_>>>().map_err(zrodlo)?;
        wpisy.sort_by_key(|w| w.file_name());
        let mut foldery = vec![];
        for w in wpisy {
            let n = w.file_name();
            // Dowiązania prowadzą poza folder, czasem w kółko
            let (Ok(t), false) = (w.file_type(), zbedny(&n)) else { continue };
            if t.is_symlink() {
                continue;
            }
            let chmura = w.metadata().is_ok_and(|m| m.file_attributes() & CHMURA != 0);
            let nazwa = n.to_string_lossy().into_owned();
            let p = w.path();
            let i = self.dodaj(numer, nazwa.clone(), p.clone(), t.is_dir(), chmura)?;
            if t.is_dir() {
                foldery.push((i, p, nazwa));
            }
        }
        Ok(foldery)
    }
}

impl Zrodlo {
    /// `zapowiedz` jest wtedy, gdy odbiorca już się na coś zgodził.
    pub fn zbierz(zrodla: Vec<PathBuf>, zapowiedz: Option<Spisane>, kawalek: u32) -> Result<Self, BladPlikow> {
        let mut z = Zbieracz::default();
        let mut stos = vec![];
        let mut nazwy_wierzchu = vec![];
        for p in &zrodla {
            let nazwa = nazwa_zrodla(p);
            let zle = |_| BladPlikow::Zrodlo(nazwa.clone());
            let d = doslowna(p).map_err(zle)?;
            // Tu dowiązanie jest rozwijane, bo człowiek wskazał je sam
            let m = fs::metadata(&d).map_err(zle)?;
            let chmura = m.file_attributes() & CHMURA != 0;
            let i = z.dodaj(0, nazwa.clone(), d.clone(), m.is_dir(), chmura)?;
            if m.is_dir() {
                stos.push((i, d, nazwa.clone()));
            }
            nazwy_wierzchu.push(nazwa);
        }
        let Some(pierwsza) = nazwy_wierzchu.first() else { return Err(BladPlikow::Zrodlo("nic".into())) };
        let nazwa = nazwy::paczki(pierwsza, nazwy_wierzchu.len());
        while let Some((i, p, n)) = stos.pop() {
            stos.extend(z.folder(i, &p, &n)?.into_iter().rev());
        }
        let mut h = blake3::Hasher::new();
        for s in &z.stemple {
            let s = s.map(|s| [s.bajty, s.zapis as u64, s.zmiana as u64, s.numer]).unwrap_or_default();
            s.iter().for_each(|l| {
                h.update(&l.to_le_bytes());
            });
        }
        let spis = Spis { stemple: h.finalize().to_hex().to_string(), wpisy: z.wpisy };
        let (Some(bajty), Some(uklad)) = (spis.bajty(), Uklad::nowy(&spis.wpisy, kawalek)) else {
            return Err(BladPlikow::ZaDuzo);
        };
        let json = spis.zapis();
        if json.len() > MAX_SPIS {
            return Err(BladPlikow::ZaDuzo);
        }
        let spisane = Spisane { nazwa, plikow: spis.plikow(), bajty };
        Ok(Self {
            zrodla,
            zapowiedz: zapowiedz.unwrap_or_else(|| spisane.clone()),
            spisane,
            wersja: wersja_spisu(&json),
            json,
            spis,
            uklad,
            sciezki: z.sciezki,
            stemple: z.stemple,
        })
    }

    /// Te same źródła jeszcze raz. Odbiorca zgodził się na zapowiedź, więc większa paczka to błąd.
    pub fn odswiez(&self, kawalek: u32) -> Result<Self, BladPlikow> {
        let nowe = Self::zbierz(self.zrodla.clone(), Some(self.zapowiedz.clone()), kawalek)?;
        if nowe.spisane.bajty > self.zapowiedz.bajty || nowe.spisane.plikow > self.zapowiedz.plikow {
            return Err(BladPlikow::Wieksza);
        }
        Ok(nowe)
    }

    pub fn kawalek(&self, i: u32) -> Result<Vec<u8>, Odczyt> {
        let mut b = Vec::with_capacity(self.uklad.dlugosc(i));
        for c in self.uklad.czesci(i) {
            let nazwa = self.spis.wpisy[c.wpis].nazwa.clone();
            let f = match crate::bledy::ponawiaj(std::time::Duration::from_secs(20), || {
                OpenOptions::new().read(true).custom_flags(FILE_FLAG_OPEN_NO_RECALL).open(&self.sciezki[c.wpis])
            }) {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(Odczyt::Zmiana(nazwa)),
                Err(_) => return Err(BladPlikow::Zrodlo(nazwa).into()),
            };
            let zle = |_| Odczyt::Blad(BladPlikow::Zrodlo(nazwa.clone()));
            let przed = opis(&f).map_err(zle)?;
            if przed.chmura {
                return Err(BladPlikow::Chmura(nazwa).into());
            }
            if Some(przed.stempel) != self.stemple[c.wpis] {
                return Err(Odczyt::Zmiana(nazwa));
            }
            let start = b.len();
            b.resize(start + c.ile, 0);
            match czytaj_od(&f, c.od, &mut b[start..]) {
                Err(e) if e.kind() == io::ErrorKind::UnexpectedEof => return Err(Odczyt::Zmiana(nazwa)),
                w => w.map_err(zle)?,
            }
            // Zapis w trakcie czytania od razu zmienia czasy, nawet gdy program nie zamknął jeszcze pliku
            if opis(&f).map_err(zle)?.stempel != przed.stempel {
                return Err(Odczyt::Zmiana(nazwa));
            }
        }
        Ok(b)
    }

    pub fn zapisz(&self, p: &Path) -> io::Result<()> {
        let tekst = |p: &PathBuf| p.to_str().map(str::to_owned).ok_or(io::ErrorKind::InvalidData);
        let s = |s: &Spisane| (s.nazwa.clone(), s.plikow, s.bajty);
        let z = Zapisane {
            zrodla: self.zrodla.iter().map(tekst).collect::<Result<_, _>>()?,
            zapowiedz: s(&self.zapowiedz),
            spisane: s(&self.spisane),
            json: String::from_utf8(self.json.clone()).map_err(io::Error::other)?,
            sciezki: self.sciezki.iter().map(tekst).collect::<Result<_, _>>()?,
            stemple: self.stemple.iter().map(|s| s.map(|s| (s.bajty, s.zapis, s.zmiana, s.numer))).collect(),
        };
        zapisz_trwale(p, &serde_json::to_vec(&z)?)
    }

    pub fn wczytaj(p: &Path, kawalek: u32) -> io::Result<Self> {
        let z: Zapisane = serde_json::from_slice(&fs::read(p)?)?;
        let json = z.json.into_bytes();
        let wersja = wersja_spisu(&json);
        let spis = Spis::wczytaj(&json, &wersja).ok_or(io::ErrorKind::InvalidData)?;
        let uklad = Uklad::nowy(&spis.wpisy, kawalek).ok_or(io::ErrorKind::InvalidData)?;
        let s = |(nazwa, plikow, bajty)| Spisane { nazwa, plikow, bajty };
        let stempel = |(bajty, zapis, zmiana, numer)| Stempel { bajty, zapis, zmiana, numer };
        if z.sciezki.len() != spis.wpisy.len() || z.stemple.len() != spis.wpisy.len() {
            return Err(io::ErrorKind::InvalidData.into());
        }
        Ok(Self {
            zrodla: z.zrodla.into_iter().map(PathBuf::from).collect(),
            zapowiedz: s(z.zapowiedz),
            spisane: s(z.spisane),
            spis,
            json,
            wersja,
            uklad,
            sciezki: z.sciezki.into_iter().map(PathBuf::from).collect(),
            stemple: z.stemple.into_iter().map(|s| s.map(stempel)).collect(),
        })
    }
}

pub fn czytaj_od(f: &File, mut od: u64, mut b: &mut [u8]) -> io::Result<()> {
    while !b.is_empty() {
        let n = f.seek_read(b, od)?;
        if n == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        od += n as u64;
        b = &mut b[n..];
    }
    Ok(())
}
