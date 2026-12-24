//! Styki Przesmyku. Tu są tylko rzeczy, o których muszą wiedzieć co najmniej dwie części programu.
//!
//! - [`kod`]: „Miedziany Borsuk 4827”, zaproszenie, podpowiedzi przy pisaniu
//! - [`tozsamosc`]: klucz Przesmyku i podpisany nim punkt iroh, zapis na dysku pod ochroną Windows
//! - [`protokol`]: co idzie przez sieć między dwoma komputerami
//! - [`rura`]: co idzie przez nazwany potok między Claude Code a programem
//! - [`okno`]: co widzi okno i co może zlecić
//! - [`styki`]: sieć i odbiorca listów widziane z silnika
//! - [`profil`]: gdzie leżą dane i jak nazywa się potok, osobno dla każdego profilu

pub mod kod;
pub mod okno;
pub mod profil;
pub mod protokol;
pub mod rura;
pub mod styki;
pub mod tozsamosc;

mod numery;
pub use numery::{Klucz, Nr};

/// Czas w milisekundach od 1970 roku, według zegara tego komputera.
pub fn teraz_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub const MINUTA_MS: i64 = 60_000;
pub const GODZINA_MS: i64 = 60 * MINUTA_MS;
pub const DOBA_MS: i64 = 24 * GODZINA_MS;
