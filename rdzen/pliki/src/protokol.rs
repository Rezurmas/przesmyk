//! Co leci strumieniami plików. Liczby od najmłodszego bajtu.
//!
//! Każdy strumień zaczyna się nagłówkiem. Jest jeden strumień sterujący na próbę i do kilku strumieni z danymi.
//! Strumień danych niesie kolejno kawałki, a druga strona odpowiada jednym bajtem dopiero, gdy kawałek jest na dysku.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt};
use wspolne::Nr;

use crate::{
    mapa::Suma,
    spis::{MAX_KAWALKOW, MAX_SPIS},
};

type Czytaj = Box<dyn AsyncRead + Send + Sync + Unpin>;

const WERSJA: u8 = 1;
/// Tylu złych kawałków naraz odbiorca nie wypisuje. Reszta wyjdzie przy następnym sprawdzeniu.
pub const MAX_BRAKOW: usize = 1 << 16;

fn zle() -> io::Error {
    io::ErrorKind::InvalidData.into()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rodzaj {
    Sterujacy,
    Dane,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Naglowek {
    pub rodzaj: Rodzaj,
    pub nr: Nr,
    /// Losowy numer próby. Nowa próba odsuwa starą, która mogła utknąć na martwej drodze.
    pub proba: u64,
    pub wersja: Suma,
}

impl Naglowek {
    const DLUGOSC: usize = 58;

    pub fn bajty(&self) -> Vec<u8> {
        let mut b = vec![WERSJA, matches!(self.rodzaj, Rodzaj::Dane) as u8];
        b.extend(self.nr.bajty());
        b.extend(self.proba.to_le_bytes());
        b.extend(self.wersja);
        b
    }

    pub async fn czytaj(r: &mut Czytaj) -> io::Result<Self> {
        let mut b = [0; Self::DLUGOSC];
        r.read_exact(&mut b).await?;
        let rodzaj = match (b[0], b[1]) {
            (WERSJA, 0) => Rodzaj::Sterujacy,
            (WERSJA, 1) => Rodzaj::Dane,
            _ => return Err(zle()),
        };
        Ok(Self {
            rodzaj,
            nr: Nr::z_bajtow(&b[2..18]).ok_or_else(zle)?,
            proba: u64::from_le_bytes(b[18..26].try_into().map_err(|_| zle())?),
            wersja: b[26..58].try_into().map_err(|_| zle())?,
        })
    }
}

async fn blok(r: &mut Czytaj, najwyzej: usize) -> io::Result<Vec<u8>> {
    let n = r.read_u32_le().await? as usize;
    if n > najwyzej {
        return Err(zle());
    }
    dokladnie(r, n, |_| {}).await
}

/// Pamięć rośnie razem z tym, co naprawdę przyszło, a nie z tym, co druga strona obiecała.
/// `doszlo` po każdej porcji dowiaduje się, ile jest już razem.
pub async fn dokladnie(r: &mut Czytaj, n: usize, mut doszlo: impl FnMut(usize)) -> io::Result<Vec<u8>> {
    let mut b = Vec::with_capacity(n.min(1 << 20));
    let mut r = r.take(n as u64);
    while b.len() < n {
        if r.read_buf(&mut b).await? == 0 {
            break;
        }
        doszlo(b.len());
    }
    if b.len() == n { Ok(b) } else { Err(io::ErrorKind::UnexpectedEof.into()) }
}

fn z_blokiem(rodzaj: u8, b: &[u8]) -> Vec<u8> {
    let mut w = vec![rodzaj];
    w.extend((b.len() as u32).to_le_bytes());
    w.extend(b);
    w
}

/// Strumieniem sterującym od odbiorcy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OdOdbiorcy {
    /// Nie ma zgody, nie ma takiej paczki albo jest czyjaś inna. Obcy nie dowie się, co z tego.
    Nieznana,
    Cala,
    DajSpis,
    ZlySpis,
    /// Po jednym bicie na kawałek, który już jest na dysku.
    Mapa(Vec<u8>),
    /// Bajty na dysku odbiorcy.
    Postep(u64),
    Pracuje,
    /// Te kawałki po zapisaniu okazały się inne i trzeba je przysłać jeszcze raz.
    Braki(Vec<u32>),
}

impl OdOdbiorcy {
    pub fn bajty(&self) -> Vec<u8> {
        match self {
            Self::Nieznana => vec![0],
            Self::Cala => vec![1],
            Self::DajSpis => vec![2],
            Self::ZlySpis => vec![3],
            Self::Mapa(b) => z_blokiem(4, b),
            Self::Postep(n) => [&[5][..], &n.to_le_bytes()].concat(),
            Self::Pracuje => vec![6],
            Self::Braki(b) => z_blokiem(7, &b.iter().flat_map(|i| i.to_le_bytes()).collect::<Vec<_>>()),
        }
    }

    pub async fn czytaj(r: &mut Czytaj) -> io::Result<Self> {
        Ok(match r.read_u8().await? {
            0 => Self::Nieznana,
            1 => Self::Cala,
            2 => Self::DajSpis,
            3 => Self::ZlySpis,
            4 => Self::Mapa(blok(r, (MAX_KAWALKOW / 8) as usize).await?),
            5 => Self::Postep(r.read_u64_le().await?),
            6 => Self::Pracuje,
            7 => {
                let b = blok(r, MAX_BRAKOW * 4).await?;
                Self::Braki(b.as_chunks().0.iter().copied().map(u32::from_le_bytes).collect())
            }
            _ => return Err(zle()),
        })
    }
}

/// Strumieniem sterującym od nadawcy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OdNadawcy {
    /// Spakowany zapis spisu.
    Spis(Vec<u8>),
    /// Odbiorca potwierdził wszystkie kawałki. Może sprawdzić całość.
    Koniec,
    Pracuje,
}

impl OdNadawcy {
    pub fn bajty(&self) -> Vec<u8> {
        match self {
            Self::Spis(b) => z_blokiem(10, b),
            Self::Koniec => vec![11],
            Self::Pracuje => vec![12],
        }
    }

    pub async fn czytaj(r: &mut Czytaj) -> io::Result<Self> {
        Ok(match r.read_u8().await? {
            // Spakowany spis bywa odrobinę dłuższy od zwykłego
            10 => Self::Spis(blok(r, MAX_SPIS + (1 << 16)).await?),
            11 => Self::Koniec,
            12 => Self::Pracuje,
            _ => return Err(zle()),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kawalek {
    pub numer: u32,
    pub spakowany: bool,
    pub dlugosc: u32,
    /// Suma treści po rozpakowaniu.
    pub suma: Suma,
}

impl Kawalek {
    pub fn bajty(&self) -> Vec<u8> {
        let mut b = self.numer.to_le_bytes().to_vec();
        b.push(self.spakowany as u8);
        b.extend(self.dlugosc.to_le_bytes());
        b.extend(self.suma);
        b
    }

    /// `None`: nadawca porządnie zamknął strumień.
    pub async fn czytaj(r: &mut Czytaj) -> io::Result<Option<Self>> {
        let mut b = [0; 41];
        if r.read(&mut b[..1]).await? == 0 {
            return Ok(None);
        }
        r.read_exact(&mut b[1..]).await?;
        let liczba = |z: &[u8]| z.try_into().map(u32::from_le_bytes).map_err(|_| zle());
        Ok(Some(Self {
            numer: liczba(&b[..4])?,
            spakowany: match b[4] {
                0 => false,
                1 => true,
                _ => return Err(zle()),
            },
            dlugosc: liczba(&b[5..9])?,
            suma: b[9..].try_into().map_err(|_| zle())?,
        }))
    }
}

/// Odpowiedzi na kawałek.
pub const ZAPISANY: u8 = 0;
pub const ZLA_SUMA: u8 = 1;

#[cfg(test)]
mod testy {
    use super::*;

    #[tokio::test]
    async fn wszystko_wraca_takie_samo() {
        let n = Naglowek { rodzaj: Rodzaj::Dane, nr: Nr::losowy(), proba: u64::MAX - 3, wersja: [7; 32] };
        let mut b = n.bajty();
        let od_odbiorcy = [
            OdOdbiorcy::Nieznana,
            OdOdbiorcy::Cala,
            OdOdbiorcy::DajSpis,
            OdOdbiorcy::ZlySpis,
            OdOdbiorcy::Mapa(vec![1, 2, 3]),
            OdOdbiorcy::Postep(1 << 40),
            OdOdbiorcy::Pracuje,
            OdOdbiorcy::Braki(vec![0, 70_000, u32::MAX]),
        ];
        let od_nadawcy = [OdNadawcy::Spis(vec![9; 5]), OdNadawcy::Koniec, OdNadawcy::Pracuje];
        let k = Kawalek { numer: 5, spakowany: true, dlugosc: 4 << 20, suma: [3; 32] };
        od_odbiorcy.iter().for_each(|w| b.extend(w.bajty()));
        od_nadawcy.iter().for_each(|w| b.extend(w.bajty()));
        b.extend(k.bajty());
        let mut r: Czytaj = Box::new(io::Cursor::new(b));
        assert_eq!(Naglowek::czytaj(&mut r).await.unwrap(), n);
        for w in od_odbiorcy {
            assert_eq!(OdOdbiorcy::czytaj(&mut r).await.unwrap(), w);
        }
        for w in od_nadawcy {
            assert_eq!(OdNadawcy::czytaj(&mut r).await.unwrap(), w);
        }
        assert_eq!(Kawalek::czytaj(&mut r).await.unwrap(), Some(k));
        assert_eq!(Kawalek::czytaj(&mut r).await.unwrap(), None);
    }

    #[tokio::test]
    async fn klamstwo_o_dlugosci_nie_zajmuje_pamieci() {
        let mut za_duzo = vec![4];
        za_duzo.extend(u32::MAX.to_le_bytes());
        let mut r: Czytaj = Box::new(io::Cursor::new(za_duzo));
        assert_eq!(OdOdbiorcy::czytaj(&mut r).await.unwrap_err().kind(), io::ErrorKind::InvalidData);
        let mut urwane = vec![10];
        urwane.extend((MAX_SPIS as u32).to_le_bytes());
        let mut r: Czytaj = Box::new(io::Cursor::new(urwane));
        assert_eq!(OdNadawcy::czytaj(&mut r).await.unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    }
}
