//! Drobiazgi, o które prosi silnik, a które umie tylko Windows: schowek, okna wyboru i start razem z komputerem.

use std::{
    io,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};

use anyhow::{Context, Result};
use tauri::WebviewWindow;
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS},
    System::Registry::{HKEY_CURRENT_USER, REG_SZ, RegDeleteKeyValueW, RegSetKeyValueW},
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

/// Z tym słowem uruchamia nas Windows po zalogowaniu. Okno zostaje wtedy schowane.
pub const CICHO: &str = "--cicho";

pub fn kopiuj(tekst: String) -> Result<()> {
    arboard::Clipboard::new().and_then(|mut s| s.set_text(tekst)).context("schowek jest zajęty")
}

/// Okno wyboru zatrzymuje wątek, więc wołać tylko z osobnego.
pub fn wybierz_folder(okno: &WebviewWindow, tytul: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().set_parent(okno).set_title(tytul).pick_folder()
}

pub fn wybierz_pliki(okno: &WebviewWindow, tytul: &str) -> Vec<PathBuf> {
    rfd::FileDialog::new().set_parent(okno).set_title(tytul).pick_files().unwrap_or_default()
}

/// Otwiera folder w programie, którego ktoś do tego używa. Wołać z wątku, który może poczekać.
pub fn pokaz_folder(folder: &Path) -> Result<()> {
    // Ukośnik na końcu mówi, że to folder. Bez niego Windows uruchomiłby leżący obok program o tej samej nazwie.
    let sciezka = szeroki(&format!(r"{}\", folder.display()));
    // SAFETY: tekst kończy się zerem i żyje do końca wywołania, a puste wskaźniki są tu dozwolone.
    let kod = unsafe { ShellExecuteW(null_mut(), null(), sciezka.as_ptr(), null(), null(), SW_SHOWNORMAL) } as usize;
    anyhow::ensure!(kod > 32, "Windows oddał kod {kod}");
    Ok(())
}

/// Gdy okna jeszcze nie ma, bo program nie wystartował.
pub fn powiedz(tekst: &str) {
    rfd::MessageDialog::new().set_level(rfd::MessageLevel::Error).set_title("Przesmyk").set_description(tekst).show();
}

/// Wpis należy do profilu, żeby program do prób nie podmienił zwykłego.
pub fn autostart(profil: &str, tak: bool) -> Result<()> {
    let klucz = szeroki(r"Software\Microsoft\Windows\CurrentVersion\Run");
    let nazwa = szeroki(&if profil.is_empty() { "Przesmyk".to_owned() } else { format!("Przesmyk-{profil}") });
    let kod = if tak {
        let program = std::env::current_exe().context("nie wiem, gdzie jest program")?;
        let wpis = szeroki(&format!("\"{}\" {CICHO}", program.display()));
        // SAFETY: wszystkie teksty kończą się zerem i żyją do końca wywołania, a rozmiar jest w bajtach razem z zerem.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, klucz.as_ptr(), nazwa.as_ptr(), REG_SZ, wpis.as_ptr().cast(), (wpis.len() * 2) as u32) }
    } else {
        // SAFETY: jak wyżej.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, klucz.as_ptr(), nazwa.as_ptr()) } {
            ERROR_FILE_NOT_FOUND => ERROR_SUCCESS,
            kod => kod,
        }
    };
    if kod == ERROR_SUCCESS { Ok(()) } else { Err(io::Error::from_raw_os_error(kod as i32)).context("Windows nie zapisał startu z komputerem") }
}

fn szeroki(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
