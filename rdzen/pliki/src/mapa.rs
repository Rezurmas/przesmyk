//! Które kawałki są już na dysku. Dopisywany plik obok danych: najpierw dane, potem wpis, więc wpis nigdy nie kłamie.
//!
//! Nagłówek to wersja paczki. Każdy wpis ma 40 bajtów: numer, suma kawałka i 4 bajty kontroli. Po zaniku prądu ostatni
//! wpis bywa urwany, dlatego czytamy do pierwszego złego, a resztę odcinamy.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

pub type Suma = [u8; 32];
const WPIS: usize = 40;

pub struct Mapa {
    sciezka: PathBuf,
    plik: Option<File>,
    wersja: Suma,
    sumy: Vec<Option<Suma>>,
    dlugosc: u64,
}

fn wpis(wersja: &Suma, i: u32, s: &Suma) -> [u8; WPIS] {
    let mut w = [0; WPIS];
    w[..4].copy_from_slice(&i.to_le_bytes());
    w[4..36].copy_from_slice(s);
    let mut h = blake3::Hasher::new_keyed(wersja);
    h.update(&w[..36]);
    w[36..].copy_from_slice(&h.finalize().as_bytes()[..4]);
    w
}

impl Mapa {
    /// Mapa bez pliku, dopóki prawdziwa nie zostanie otwarta.
    pub fn pusta() -> Self {
        Self { sciezka: PathBuf::new(), plik: None, wersja: [0; 32], sumy: vec![], dlugosc: 0 }
    }

    /// Mapa innej wersji paczki liczy się jak żadna.
    pub fn otworz(sciezka: &Path, wersja: &Suma, kawalkow: u32) -> io::Result<Self> {
        let mut plik = OpenOptions::new().read(true).write(true).create(true).truncate(false).open(sciezka)?;
        let mut b = vec![];
        plik.read_to_end(&mut b)?;
        let sumy = vec![None; kawalkow as usize];
        let mut m = Self { sciezka: sciezka.to_owned(), plik: None, wersja: *wersja, sumy, dlugosc: 32 };
        if !b.starts_with(wersja) {
            plik.set_len(0)?;
            plik.seek(SeekFrom::Start(0))?;
            plik.write_all(wersja)?;
            plik.sync_data()?;
            m.plik = Some(plik);
            return Ok(m);
        }
        for w in b[32..].as_chunks::<WPIS>().0 {
            let (Ok(i), Ok(s)) = (w[..4].try_into().map(u32::from_le_bytes), Suma::try_from(&w[4..36])) else { break };
            if wpis(wersja, i, &s) != *w || i >= kawalkow {
                break;
            }
            m.zapamietaj(i, s);
            m.dlugosc += WPIS as u64;
        }
        plik.set_len(m.dlugosc)?;
        plik.seek(SeekFrom::End(0))?;
        m.plik = Some(plik);
        Ok(m)
    }

    fn zapamietaj(&mut self, i: u32, s: Suma) {
        if let Some(m) = self.sumy.get_mut(i as usize) {
            *m = Some(s);
        }
    }

    /// Wołać dopiero, gdy dane kawałka są na dysku.
    pub fn dopisz(&mut self, i: u32, s: Suma) -> io::Result<()> {
        let w = wpis(&self.wersja, i, &s);
        let plik = self.plik.as_mut().ok_or(io::ErrorKind::NotFound)?;
        if let Err(e) = plik.write_all(&w).and_then(|()| plik.sync_data()) {
            // Urwany wpis przesunąłby wszystkie następne
            plik.set_len(self.dlugosc)?;
            plik.seek(SeekFrom::End(0))?;
            return Err(e);
        }
        self.dlugosc += WPIS as u64;
        self.zapamietaj(i, s);
        Ok(())
    }

    /// Te kawałki okazały się na dysku inne, niż były. Trzeba je przysłać jeszcze raz.
    pub fn zapomnij(&mut self, zle: &[u32]) -> io::Result<()> {
        for &i in zle {
            if let Some(m) = self.sumy.get_mut(i as usize) {
                *m = None;
            }
        }
        let mut b = self.wersja.to_vec();
        for (i, s) in self.sumy.iter().enumerate() {
            if let Some(s) = s {
                b.extend(wpis(&self.wersja, i as u32, s));
            }
        }
        // Najpierw zamykamy, bo Windows nie podmieni otwartego pliku
        self.plik = None;
        zapisz_trwale(&self.sciezka, &b)?;
        let mut plik = OpenOptions::new().read(true).write(true).open(&self.sciezka)?;
        plik.seek(SeekFrom::End(0))?;
        self.plik = Some(plik);
        self.dlugosc = b.len() as u64;
        Ok(())
    }

    pub fn suma(&self, i: u32) -> Option<Suma> {
        self.sumy.get(i as usize).copied().flatten()
    }
    #[cfg(test)]
    pub fn ile(&self) -> usize {
        self.sumy.iter().flatten().count()
    }
    pub fn brakuje(&self) -> Vec<u32> {
        self.sumy.iter().enumerate().filter(|(_, s)| s.is_none()).map(|(i, _)| i as u32).collect()
    }

    /// Po jednym bicie na kawałek, od najmłodszego.
    pub fn bity(&self) -> Vec<u8> {
        let mut b = vec![0; self.sumy.len().div_ceil(8)];
        for (i, _) in self.sumy.iter().enumerate().filter(|(_, s)| s.is_some()) {
            b[i / 8] |= 1 << (i % 8);
        }
        b
    }
}

/// Cały plik albo stary, albo nowy, nigdy połowa.
pub fn zapisz_trwale(p: &Path, b: &[u8]) -> io::Result<()> {
    let obok = p.with_extension("nowy");
    let mut f = File::create(&obok)?;
    f.write_all(b)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&obok, p)
}

#[cfg(test)]
mod testy {
    use super::*;

    fn folder(n: &str) -> PathBuf {
        let f = std::env::temp_dir().join(format!("przesmyk-mapa-{n}-{}", wspolne::Nr::losowy()));
        fs::create_dir_all(&f).unwrap();
        f
    }

    #[test]
    fn wpisy_przezywaja_i_urwany_znika() {
        let f = folder("urwany");
        let (p, v) = (f.join("mapa"), [7; 32]);
        let mut m = Mapa::otworz(&p, &v, 10).unwrap();
        for i in [0, 3, 9] {
            m.dopisz(i, [i as u8; 32]).unwrap();
        }
        assert_eq!(m.bity(), [0b1001, 0b10]);
        drop(m);
        let pelna = fs::read(&p).unwrap();
        // Urwanie w każdym miejscu ostatniego wpisu zostawia dwa poprzednie, a następny wpis trafia na swoje miejsce
        for ile in 1..=WPIS {
            fs::write(&p, &pelna[..pelna.len() - ile]).unwrap();
            let mut m = Mapa::otworz(&p, &v, 10).unwrap();
            assert_eq!((m.ile(), m.suma(3), m.suma(9)), (2, Some([3; 32]), None), "bez {ile} B");
            m.dopisz(5, [5; 32]).unwrap();
            drop(m);
            assert_eq!(Mapa::otworz(&p, &v, 10).unwrap().bity(), [0b101001, 0]);
        }
        let mut zepsuta = pelna.clone();
        zepsuta[32 + WPIS + 10] ^= 1;
        fs::write(&p, &zepsuta).unwrap();
        assert_eq!(Mapa::otworz(&p, &v, 10).unwrap().ile(), 1, "za złym wpisem niczemu nie wierzymy");
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn inna_wersja_zaczyna_od_zera_a_zle_kawalki_znikaja() {
        let f = folder("wersja");
        let p = f.join("mapa");
        let mut m = Mapa::otworz(&p, &[1; 32], 4).unwrap();
        for i in 0..4 {
            m.dopisz(i, [i as u8; 32]).unwrap();
        }
        assert!(m.brakuje().is_empty());
        m.zapomnij(&[1, 2]).unwrap();
        assert_eq!((m.ile(), m.brakuje()), (2, vec![1, 2]));
        m.dopisz(2, [8; 32]).unwrap();
        drop(m);
        let m = Mapa::otworz(&p, &[1; 32], 4).unwrap();
        assert_eq!([0, 1, 2, 3].map(|i| m.suma(i).map(|s| s[0])), [Some(0), None, Some(8), Some(3)]);
        drop(m);
        assert_eq!(Mapa::otworz(&p, &[2; 32], 4).unwrap().ile(), 0);
        fs::remove_dir_all(f).unwrap();
    }
}
