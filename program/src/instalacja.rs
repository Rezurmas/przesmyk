//! Czego chce od programu instalator. Nie ma tu żadnych okien, bo odinstalowanie bywa ciche: wynikiem jest kod wyjścia,
//! a zdanie dla człowieka mówi `instalator/przesmyk.iss`.

use std::{
    fs, io,
    path::PathBuf,
    thread::sleep,
    time::{Duration, Instant},
};

use anyhow::{Context, Result};
use wspolne::{
    profil::Profil,
    rura::{self, Klient, Prosba},
};

use crate::system;

/// Zamyka działający program i czeka, aż naprawdę zniknie, bo dopiero wtedy da się podmienić jego plik.
const ZAKONCZ: &str = "--zakoncz";
/// To samo, a potem sprzątanie: [`calosc::odinstaluj`].
const ODINSTALUJ: &str = "--odinstaluj";
const RAZEM_Z_DANYMI: &str = "--razem-z-danymi";

// Kody wyjścia. Dwa ostatnie mogą wystąpić razem.
const DZIALA_DALEJ: i32 = 1;
const WTYCZKA_ZOSTALA: i32 = 2;
const DANE_ZOSTALY: i32 = 4;

/// Grzeczne zamknięcie trwa najwyżej 5 sekund, a na końcu Windows zamyka jeszcze okna.
const NA_ZAMKNIECIE: Duration = Duration::from_secs(15);

/// `None`: to zwykły start programu.
pub fn na_prosbe(argumenty: &[String]) -> Option<i32> {
    let jest = |a: &str| argumenty.iter().any(|x| x == a);
    if !jest(ZAKONCZ) && !jest(ODINSTALUJ) {
        return None;
    }
    let Ok(profil) = Profil::z_otoczenia() else { return Some(DZIALA_DALEJ) };
    if !zamknij(&profil) {
        return Some(DZIALA_DALEJ);
    }
    Some(if jest(ODINSTALUJ) { sprzatnij(&profil, jest(RAZEM_Z_DANYMI)) } else { 0 })
}

fn zamknij(profil: &Profil) -> bool {
    let mut k = match Klient::polacz(&profil.rura, Duration::from_secs(2)) {
        Ok(k) => k,
        Err(e) => return e.kind() == io::ErrorKind::NotFound,
    };
    let Some(znak) = k.znak() else { return true };
    // Odpowiedź niczego by nie powiedziała: liczy się dopiero to, że programu nie ma
    let _ = k.wyslij(&Prosba::Zakoncz);
    let koniec = Instant::now() + NA_ZAMKNIECIE;
    while rura::zyje(&znak) {
        if Instant::now() > koniec {
            return false;
        }
        sleep(Duration::from_millis(50));
    }
    true
}

fn sprzatnij(profil: &Profil, z_danymi: bool) -> i32 {
    let (Ok(mcp), Ok(rt)) = (mcp(), tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build()) else {
        return WTYCZKA_ZOSTALA | DANE_ZOSTALY;
    };
    let z = rt.block_on(calosc::odinstaluj(profil, mcp, None, vec![], z_danymi));
    (if z.wtyczka { WTYCZKA_ZOSTALA } else { 0 }) | (if z.dane { DANE_ZOSTALY } else { 0 })
}

/// Program, który uruchamia Claude Code. Leży zawsze obok naszego.
pub fn mcp() -> Result<PathBuf> {
    Ok(std::env::current_exe().context("nie wiem, gdzie jest program")?.with_file_name("przesmyk-mcp.exe"))
}

/// Program mógł zostać odinstalowany i wrócić na te same dane albo zmienić miejsce. Przełącznik w oknie ma mówić prawdę.
pub fn po_starcie(profil: &str, autostart: bool) {
    if autostart && let Err(e) = system::autostart(profil, true) {
        tracing::warn!(blad = format!("{e:#}"), "nie odświeżyłem startu z Windows");
    }
    let Ok(mcp) = mcp() else { return };
    let Some(Ok(obok)) = mcp.parent().map(fs::read_dir) else { return };
    for p in obok.flatten().filter(|p| odsuniety(&p.file_name().to_string_lossy())) {
        // Otwarta rozmowa z Claude Code trzyma swój stary plik do końca. Wtedy zniknie przy następnym starcie.
        let _ = fs::remove_file(p.path());
    }
}

/// Tak instalator odsuwa plik, którego nie może podmienić, bo używa go otwarta rozmowa.
fn odsuniety(nazwa: &str) -> bool {
    nazwa.starts_with("przesmyk-mcp.stary-") && nazwa.ends_with(".exe")
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zwykly_start_to_nie_prosba_instalatora() {
        for a in [&[][..], &[system::CICHO.to_owned()], &[RAZEM_Z_DANYMI.to_owned()], &["--odinstaluj-cos".to_owned()]] {
            assert_eq!(na_prosbe(a), None, "{a:?}");
        }
    }

    #[test]
    fn znika_tylko_odsuniety_plik() {
        assert!(odsuniety("przesmyk-mcp.stary-1.exe"));
        for n in ["przesmyk-mcp.exe", "przesmyk.exe", "unins000.exe", "przesmyk-mcp.stary-1.exe.bak"] {
            assert!(!odsuniety(n), "{n}");
        }
    }
}
