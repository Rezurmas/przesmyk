//! Próby całości: kilka kompletnych programów na jednym komputerze, każdy z własnymi danymi, i prawdziwe Claude Code
//! z udawaną usługą. Nic nie wychodzi poza 127.0.0.1 i nic nie dotyka prawdziwych ustawień Claude Code.

pub mod api;
mod swiat;

pub use swiat::{Komputer, Rozmowa, Swiat, claude, gotowy};

/// Konto, które ma `claude-z-kontem`.
pub const ADRES_KONTA: &str = "jan.testowy@przyklad.pl";
