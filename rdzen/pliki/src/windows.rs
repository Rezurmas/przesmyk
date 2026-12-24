//! To, czego o plikach nie powie biblioteka standardowa.

use std::{
    ffi::{OsString, c_void},
    fs::{File, OpenOptions},
    io,
    os::windows::{
        ffi::{OsStrExt, OsStringExt},
        fs::OpenOptionsExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    path::{Path, PathBuf},
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{
        BY_HANDLE_FILE_INFORMATION, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_HIDDEN, FILE_ATTRIBUTE_OFFLINE,
        FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN, FILE_BASIC_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_READ_ATTRIBUTES, FileBasicInfo, GetDiskFreeSpaceExW, GetFileInformationByHandle, GetFileInformationByHandleEx,
        MOVEFILE_WRITE_THROUGH, MoveFileExW, SetFileAttributesW,
    },
    System::{
        Power::{PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest},
        SystemServices::POWER_REQUEST_CONTEXT_VERSION,
        Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
    },
};

/// Atrybuty pliku, którego treść trzeba by dopiero ściągnąć z OneDrive albo innej chmury.
pub const CHMURA: u32 = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN;

fn tekst(p: &Path) -> Vec<u16> {
    p.as_os_str().encode_wide().chain([0]).collect()
}

fn wynik(ok: i32) -> io::Result<()> {
    if ok == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// Pełna ścieżka z `\\?\`. Windows nie poprawia w niej nazw i nie ogranicza jej do 260 znaków.
pub fn doslowna(p: &Path) -> io::Result<PathBuf> {
    let p = std::path::absolute(p)?;
    Ok(OsString::from_wide(&z_przedrostkiem(&p.as_os_str().encode_wide().collect::<Vec<_>>())).into())
}

/// `C:\a` to `\\?\C:\a`, a `\\nas\a` to `\\?\UNC\nas\a`.
fn z_przedrostkiem(p: &[u16]) -> Vec<u16> {
    let w = |t: &str| t.encode_utf16().collect::<Vec<_>>();
    if p.starts_with(&w(r"\\?\")) || p.starts_with(&w(r"\\.\")) {
        return p.to_vec();
    }
    match p.strip_prefix(&w(r"\\")[..]) {
        Some(reszta) => [w(r"\\?\UNC\"), reszta.to_vec()].concat(),
        None => [w(r"\\?\"), p.to_vec()].concat(),
    }
}

/// Ścieżka taka, jaką widzi człowiek, bez przedrostka.
pub fn ludzka(p: &Path) -> PathBuf {
    let t: Vec<u16> = p.as_os_str().encode_wide().collect();
    let w = |t: &str| t.encode_utf16().collect::<Vec<_>>();
    if let Some(r) = t.strip_prefix(&w(r"\\?\UNC\")[..]) {
        return OsString::from_wide(&[w(r"\\"), r.to_vec()].concat()).into();
    }
    match t.strip_prefix(&w(r"\\?\")[..]) {
        Some(r) => OsString::from_wide(r).into(),
        None => p.to_owned(),
    }
}

/// Wolne miejsce dla tego konta na dysku, na którym leży ścieżka. Sama ścieżka nie musi jeszcze istnieć.
pub fn wolne(p: &Path) -> io::Result<u64> {
    let mut jest = p;
    while !jest.exists() {
        jest = jest.parent().ok_or(io::ErrorKind::NotFound)?;
    }
    let mut b = 0;
    // SAFETY: tekst jest zakończony zerem, a pozostałe wskaźniki wolno zostawić puste.
    wynik(unsafe { GetDiskFreeSpaceExW(tekst(jest).as_ptr(), &mut b, std::ptr::null_mut(), std::ptr::null_mut()) })?;
    Ok(b)
}

/// Zmienia nazwę w obrębie dysku i wraca, gdy zmiana jest trwała. Zajętej nazwy nie nadpisuje, daje wtedy
/// [`io::ErrorKind::AlreadyExists`]. Chwilowe przeszkody ponawia do `ile`.
pub fn przenies(z: &Path, na: &Path, ile: Duration) -> io::Result<()> {
    let (z, na) = (tekst(z), tekst(na));
    // SAFETY: oba teksty są zakończone zerem.
    crate::bledy::ponawiaj(ile, || wynik(unsafe { MoveFileExW(z.as_ptr(), na.as_ptr(), MOVEFILE_WRITE_THROUGH) }))
}

pub fn ukryj(p: &Path) -> io::Result<()> {
    // SAFETY: tekst jest zakończony zerem.
    wynik(unsafe { SetFileAttributesW(tekst(p).as_ptr(), FILE_ATTRIBUTE_HIDDEN) })
}

/// Po czym poznajemy, że plik jest dokładnie taki, jak przy spisie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stempel {
    pub bajty: u64,
    pub zapis: i64,
    /// Zmienia się także wtedy, gdy program po zapisie przywraca starą datę.
    pub zmiana: i64,
    /// Program, który zapisuje przez podmianę pliku, zostawia pod tą samą nazwą inny plik.
    pub numer: u64,
}

pub struct Opis {
    pub stempel: Stempel,
    pub folder: bool,
    pub chmura: bool,
}

pub fn opis(f: &File) -> io::Result<Opis> {
    // SAFETY: obie struktury składają się z samych liczb, a rozmiary podajemy prawdziwe.
    let (p, i) = unsafe {
        let mut p: FILE_BASIC_INFO = std::mem::zeroed();
        let mut i: BY_HANDLE_FILE_INFORMATION = std::mem::zeroed();
        let h = f.as_raw_handle() as HANDLE;
        let ile = size_of::<FILE_BASIC_INFO>() as u32;
        wynik(GetFileInformationByHandleEx(h, FileBasicInfo, &raw mut p as *mut c_void, ile))?;
        wynik(GetFileInformationByHandle(h, &mut i))?;
        (p, i)
    };
    let dwa = |w: u32, n: u32| u64::from(w) << 32 | u64::from(n);
    Ok(Opis {
        stempel: Stempel {
            bajty: dwa(i.nFileSizeHigh, i.nFileSizeLow),
            zapis: p.LastWriteTime,
            zmiana: p.ChangeTime,
            numer: dwa(i.nFileIndexHigh, i.nFileIndexLow),
        },
        folder: p.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0,
        chmura: p.FileAttributes & CHMURA != 0,
    })
}

/// Sam opis, bez otwierania treści. Pliku z chmury to nie ściąga.
pub fn opis_sciezki(p: &Path) -> io::Result<Opis> {
    opis(&OpenOptions::new().access_mode(FILE_READ_ATTRIBUTES).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(p)?)
}

/// Dopóki żyje, komputer sam nie zaśnie. Ekran może zgasnąć.
pub struct Czuwanie(OwnedHandle);

impl Czuwanie {
    pub fn nowe() -> Option<Self> {
        let mut powod: Vec<u16> = "Przesmyk przesyła pliki\0".encode_utf16().collect();
        let k = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: powod.as_mut_ptr() },
        };
        // SAFETY: powód żyje do końca wywołania, a uchwyt od razu dostaje właściciela, który go zamknie.
        unsafe {
            let h = PowerCreateRequest(&k);
            if h.is_null() || h == INVALID_HANDLE_VALUE {
                return None;
            }
            let h = OwnedHandle::from_raw_handle(h as _);
            (PowerSetRequest(h.as_raw_handle() as HANDLE, PowerRequestSystemRequired) != 0).then_some(Self(h))
        }
    }
}

impl Drop for Czuwanie {
    fn drop(&mut self) {
        // SAFETY: uchwyt jest nasz i jeszcze otwarty.
        unsafe { PowerClearRequest(self.0.as_raw_handle() as HANDLE, PowerRequestSystemRequired) };
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn przedrostek_doslownej_sciezki() {
        for (z, na) in [
            (r"C:\a\b.", r"\\?\C:\a\b."),
            (r"\\nas\wspolne\a", r"\\?\UNC\nas\wspolne\a"),
            (r"\\?\C:\a", r"\\?\C:\a"),
        ] {
            let d = z_przedrostkiem(&z.encode_utf16().collect::<Vec<_>>());
            assert_eq!(String::from_utf16_lossy(&d), na);
            let l = ludzka(Path::new(na));
            assert_eq!(l.as_os_str(), if z.starts_with(r"\\?\") { r"C:\a" } else { z });
        }
        assert_eq!(doslowna(Path::new(r"C:\Windows\..\Users")).unwrap(), Path::new(r"\\?\C:\Users"));
    }

    #[test]
    fn przeniesienie_nie_nadpisuje() {
        let f = std::env::temp_dir().join(format!("przesmyk-przenies-{}", wspolne::Nr::losowy()));
        std::fs::create_dir_all(&f).unwrap();
        let (a, b) = (f.join("a.txt"), f.join("B.TXT"));
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let e = przenies(&a, &f.join("b.txt"), Duration::ZERO).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "b");
        przenies(&a, &f.join("c.txt"), Duration::ZERO).unwrap();
        assert!(!a.exists() && f.join("c.txt").exists());
        std::fs::remove_dir_all(f).unwrap();
    }
}
