//! Zdania o błędach dysku. Trafiają do okna, więc są po polsku i nigdy nie zawierają ścieżki.

use std::{
    io,
    time::{Duration, Instant},
};

use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, ERROR_BUFFER_OVERFLOW, ERROR_DEVICE_NOT_CONNECTED, ERROR_DISK_CORRUPT, ERROR_DISK_FULL,
    ERROR_FILE_CORRUPT, ERROR_FILE_NOT_FOUND, ERROR_FILENAME_EXCED_RANGE, ERROR_HANDLE_DISK_FULL, ERROR_IO_DEVICE,
    ERROR_LOCK_VIOLATION, ERROR_NOT_READY, ERROR_PATH_NOT_FOUND, ERROR_SHARING_VIOLATION, ERROR_WRITE_PROTECT,
};
use wspolne::styki::BladPlikow;

pub fn dysk(e: &io::Error) -> BladPlikow {
    let kod = e.raw_os_error().map(|k| k as u32);
    let zdanie = match kod {
        Some(ERROR_DISK_FULL | ERROR_HANDLE_DISK_FULL) => return BladPlikow::BrakMiejsca,
        Some(ERROR_ACCESS_DENIED) => "brak dostępu do folderu na pliki",
        Some(ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION) => "inny program trzyma plik",
        Some(ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) => "plik albo folder zniknął w trakcie",
        Some(ERROR_WRITE_PROTECT) => "dysk jest zabezpieczony przed zapisem",
        Some(ERROR_NOT_READY | ERROR_IO_DEVICE | ERROR_DEVICE_NOT_CONNECTED) => "dysk nie odpowiada",
        Some(ERROR_FILE_CORRUPT | ERROR_DISK_CORRUPT) => "dysk jest uszkodzony",
        Some(ERROR_FILENAME_EXCED_RANGE | ERROR_BUFFER_OVERFLOW) => "nazwa pliku jest za długa",
        Some(k) => return BladPlikow::Dysk(format!("nieznany błąd o numerze {k}")),
        None => "nieznany błąd zapisu",
    };
    BladPlikow::Dysk(zdanie.to_owned())
}

/// Antywirus, indeksowanie albo kopia zapasowa potrafi na chwilę zająć świeży plik.
pub fn chwilowy(e: &io::Error) -> bool {
    matches!(
        e.raw_os_error().map(|k| k as u32),
        Some(ERROR_ACCESS_DENIED | ERROR_SHARING_VIOLATION | ERROR_LOCK_VIOLATION)
    )
}

/// Powtarza, dopóki przeszkoda jest chwilowa i nie minęło `ile`.
pub fn ponawiaj<T>(ile: Duration, mut f: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    let koniec = Instant::now() + ile;
    let mut przerwa = Duration::from_millis(20);
    loop {
        match f() {
            Err(e) if chwilowy(&e) && Instant::now() < koniec => {}
            w => return w,
        }
        std::thread::sleep(przerwa);
        przerwa = (przerwa * 2).min(Duration::from_secs(1));
    }
}
