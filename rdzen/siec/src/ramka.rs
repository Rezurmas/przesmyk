//! Ramka: długość (u32, od najmłodszego bajtu) i treść. Pierwszy bajt strumienia, przed ramką, mówi, co to za strumień.

use bytes::Bytes;
use noq::{RecvStream, VarInt};

use crate::strumien::Zrywany;

pub const POWITANIE: u8 = 1;
pub const LIST: u8 = 2;
pub const STEROWANIE: u8 = 3;
pub const PLIK: u8 = 4;

/// Kody zamknięcia i zerwania widoczne dla drugiej strony. Odmowa jest jedna, bez wyjaśnień.
pub const KOD_KONIEC: VarInt = VarInt::from_u32(0);
pub const KOD_ODMOWA: VarInt = VarInt::from_u32(1);
pub const KOD_ZBEDNE: VarInt = VarInt::from_u32(2);
pub const KOD_PRZERWANE: VarInt = VarInt::from_u32(3);
/// List doszedł, ale druga strona nie zdołała go zapisać. Inną drogą byłoby tak samo.
pub const KOD_NIEZAPISANY: VarInt = VarInt::from_u32(4);

#[derive(Debug, thiserror::Error)]
pub enum BladRamki {
    #[error("ramka za długa: {0} bajtów")]
    ZaDluga(usize),
    #[error("strumień urwany")]
    Urwany(#[from] noq::ReadExactError),
    #[error("nie da się wysłać")]
    Wysylka(#[from] noq::WriteError),
}

/// Pisze i kończy strumień.
pub async fn wyslij(s: &mut Zrywany, rodzaj: Option<u8>, tresc: Bytes, granica: usize) -> Result<(), BladRamki> {
    let dlugosc = u32::try_from(tresc.len()).ok().filter(|_| tresc.len() <= granica).ok_or(BladRamki::ZaDluga(tresc.len()))?;
    let mut naglowek = Vec::with_capacity(5);
    naglowek.extend(rodzaj);
    naglowek.extend(dlugosc.to_le_bytes());
    s.write_all(&naglowek).await?;
    s.write_chunk(tresc).await?;
    s.zakoncz();
    Ok(())
}

pub async fn odbierz(r: &mut RecvStream, granica: usize) -> Result<Bytes, BladRamki> {
    let mut dlugosc = [0; 4];
    r.read_exact(&mut dlugosc).await?;
    let dlugosc = u32::from_le_bytes(dlugosc) as usize;
    if dlugosc > granica {
        return Err(BladRamki::ZaDluga(dlugosc));
    }
    // Pamięć rośnie razem z tym, co naprawdę przyszło, a nie z tym, co ktoś zapowiedział.
    let mut tresc = Vec::with_capacity(dlugosc.min(64 << 10));
    while tresc.len() < dlugosc {
        let bylo = tresc.len();
        tresc.resize(dlugosc.min(bylo + (64 << 10)), 0);
        r.read_exact(&mut tresc[bylo..]).await?;
    }
    Ok(tresc.into())
}
