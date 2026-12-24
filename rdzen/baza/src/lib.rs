//! Trwały zapis Przesmyku.
//!
//! SQLite w trybie WAL z `synchronous=FULL`: gdy [`Baza::zapisz`] wróci bez błędu, dane przeżyją nawet zanik prądu.
//! Każda zmiana, która musi się udać cała albo wcale, idzie w jednym wywołaniu `zapisz`.

mod osoby;
mod paczki;
mod pytania;
mod sprawy;
mod ustawienia;
mod wychodzace;

use std::{ops::Deref, path::Path};

use anyhow::{Context, Result, bail};
use rusqlite::{Connection, OpenFlags, TransactionBehavior};

pub use osoby::{NowaOsoba, Osoba};
pub use paczki::{PaczkaWBazie, StanPaczki};
pub use pytania::{Pytanie, StanPytania, WynikPytania};
pub use sprawy::SprawaWBazie;
pub use wychodzace::Wychodzacy;

const WERSJA: i64 = 1;

pub struct Baza(Connection);

/// Odczyt i zmiany. W `zapisz` działa w środku transakcji, a z samej [`Baza`] pojedynczo.
pub struct Widok<'a>(&'a Connection);

impl Baza {
    pub fn otworz(plik: &Path) -> Result<Self> {
        if let Some(f) = plik.parent() {
            std::fs::create_dir_all(f).context("nie mogę utworzyć folderu danych")?;
        }
        let c = Connection::open_with_flags(
            plik,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )
        .context("nie mogę otworzyć bazy")?;
        Self::przygotuj(c)
    }

    pub fn w_pamieci() -> Result<Self> {
        Self::przygotuj(Connection::open_in_memory()?)
    }

    fn przygotuj(mut c: Connection) -> Result<Self> {
        c.busy_timeout(std::time::Duration::from_secs(5))?;
        let tryb: String = c.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        if tryb != "wal" && tryb != "memory" {
            bail!("baza nie przyjęła trybu WAL, tylko {tryb}");
        }
        c.execute_batch("PRAGMA synchronous=FULL; PRAGMA foreign_keys=ON; PRAGMA temp_store=MEMORY; PRAGMA secure_delete=ON;")?;
        let wersja: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        match wersja {
            0 => {
                let t = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
                t.execute_batch(include_str!("schemat.sql"))?;
                t.pragma_update(None, "user_version", WERSJA)?;
                t.commit()?;
            }
            WERSJA => {}
            nowsza => bail!("bazę zapisała nowsza wersja programu ({nowsza})"),
        }
        c.set_prepared_statement_cache_capacity(128);
        Ok(Self(c))
    }

    /// Wszystko, co zrobi `f`, albo zapisze się trwale razem, albo wcale.
    pub fn zapisz<T>(&mut self, f: impl FnOnce(&Widok) -> Result<T>) -> Result<T> {
        let t = self.0.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let w = f(&Widok(&t))?;
        t.commit().context("zapis na dysk się nie udał")?;
        Ok(w)
    }

    pub fn widok(&self) -> Widok<'_> {
        Widok(&self.0)
    }
}

impl Deref for Widok<'_> {
    type Target = Connection;
    fn deref(&self) -> &Connection {
        self.0
    }
}

/// Wartość zapisywana w bazie jako stałe słowo. Nieznane słowo to błąd odczytu, a nie domyślna wartość.
macro_rules! slowa {
    ($(#[$opis:meta])* $nazwa:ident { $($(#[$o:meta])* $w:ident = $t:literal,)* }) => {
        $(#[$opis])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $nazwa { $($(#[$o])* $w,)* }
        impl $nazwa {
            pub const WSZYSTKIE: &'static [Self] = &[$(Self::$w,)*];
            pub fn slowo(self) -> &'static str {
                match self { $(Self::$w => $t,)* }
            }
        }
        impl rusqlite::ToSql for $nazwa {
            fn to_sql(&self) -> rusqlite::Result<rusqlite::types::ToSqlOutput<'_>> {
                Ok(self.slowo().into())
            }
        }
        impl rusqlite::types::FromSql for $nazwa {
            fn column_result(v: rusqlite::types::ValueRef<'_>) -> rusqlite::types::FromSqlResult<Self> {
                match v.as_str()? {
                    $($t => Ok(Self::$w),)*
                    _ => Err(rusqlite::types::FromSqlError::InvalidType),
                }
            }
        }
    };
}
use slowa;

/// Typy z `wspolne` zapisane tak samo jak w JSON, tylko bez cudzysłowów.
fn na_slowo<T: serde::Serialize>(t: &T) -> String {
    serde_json::to_value(t).ok().and_then(|v| v.as_str().map(str::to_owned)).expect("typ zapisuje się jako jedno słowo")
}

fn ze_slowa<T: serde::de::DeserializeOwned>(r: &rusqlite::Row, i: &str) -> rusqlite::Result<T> {
    let s: String = r.get(i)?;
    serde_json::from_value(s.into()).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into()))
}

fn z_json<T: serde::de::DeserializeOwned>(s: &str) -> rusqlite::Result<T> {
    serde_json::from_str(s).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, e.into()))
}

#[cfg(test)]
mod testy;
