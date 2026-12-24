//! Znak procesu Claude Code, który nas uruchomił. Serwer MCP po `/clear` dalej zna stary numer rozmowy, a zaczepy już nowy.
//! Po wspólnym rodzicu program poznaje, że to ta sama rozmowa.

use windows_sys::Win32::{
    Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
    System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS},
};
use wspolne::rura::{start_procesu, znak_procesu};

pub fn rodzic() -> Option<String> {
    let pid = pid_rodzica()?;
    // Młodszy od nas nie może być rodzicem: tamten już nie żyje, a jego numer dostał ktoś inny
    if start_procesu(pid)? > start_procesu(std::process::id())? {
        return None;
    }
    znak_procesu(pid)
}

fn pid_rodzica() -> Option<u32> {
    let ja = std::process::id();
    // SAFETY: uchwyt sprawdzamy i zamykamy, a struktura ma ustawiony własny rozmiar, jak każe opis funkcji
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if s == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut p: PROCESSENTRY32W = std::mem::zeroed();
        p.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut jest = Process32FirstW(s, &mut p) != 0;
        while jest && p.th32ProcessID != ja {
            jest = Process32NextW(s, &mut p) != 0;
        }
        CloseHandle(s);
        jest.then_some(p.th32ParentProcessID)
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn rodzic_jest_i_nie_zmienia_sie() {
        let a = rodzic().unwrap();
        assert_eq!(Some(&a), rodzic().as_ref());
        assert!(a.split_once('-').is_some_and(|(p, _)| p.parse::<u32>().is_ok()));
    }
}
