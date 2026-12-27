//! Nazwany potok między Claude Code a programem.
//!
//! Po stronie Claude Code siedzi `przesmyk-mcp.exe` (narzędzia i zaczepy). Protokół celowo nie ma żadnego
//! polecenia, które zmienia zgody, tryb albo znajomych: to robi wyłącznie okno programu.
//! Zamknięcia może zażądać instalator. To nie jest nowe prawo, bo każdy program tego konta i tak może nas zamknąć.
//! Jedna prośba i jedna odpowiedź to po jednej linii JSON.

use std::{
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, Read, Write},
    os::windows::{fs::OpenOptionsExt, io::AsRawHandle},
    time::{Duration, Instant},
};

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWrite, AsyncWriteExt},
    net::windows::named_pipe::{NamedPipeServer, ServerOptions},
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, ERROR_PIPE_BUSY, FILETIME, GetLastError, HANDLE, LocalFree, WAIT_TIMEOUT},
    Security::{
        Authorization::{ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1},
        GetTokenInformation, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
    },
    Storage::FileSystem::{SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT},
    System::{
        Pipes::GetNamedPipeServerProcessId,
        Threading::{
            GetCurrentProcess, GetProcessTimes, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
            WaitForSingleObject,
        },
    },
};

/// Najdłuższa linia. List ma do 256 KB, a w JSON urośnie najwyżej sześć razy.
pub const MAX_LINIA: usize = 4 * 1024 * 1024;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "co", rename_all = "snake_case")]
pub enum Prosba {
    Rozmowa(Rozmowa),
    /// Claude użył narzędzia. Odpowiedzią jest [`Odpowiedz::Wynik`], przy pytaniu nawet po minucie.
    Narzedzie {
        sesja: String,
        /// Patrz [`Rozmowa::proces`].
        #[serde(default, skip_serializing_if = "Option::is_none")]
        proces: Option<String>,
        folder: String,
        nazwa: String,
        argumenty: serde_json::Value,
    },
    /// Wynik narzędzia został przekazany do Claude Code. Bez tego program uznaje, że Claude go nie zobaczył.
    Odebrane,
    /// Drugi uruchomiony egzemplarz prosi pierwszy, żeby pokazał okno.
    PokazOkno,
    /// Instalator będzie podmieniał albo usuwał pliki programu.
    Zakoncz,
    Kim,
}

/// Wiadomość z zaczepu wtyczki.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Rozmowa {
    pub zdarzenie: ZdarzenieRozmowy,
    /// Identyfikator rozmowy nadany przez Claude Code.
    pub sesja: String,
    /// Stały znak działającego procesu Claude Code, taki sam w zaczepach i w serwerze MCP. Po `/clear` albo `/resume`
    /// numer rozmowy się zmienia, a serwer MCP dalej zna stary. Po tym znaku program wie, o którą rozmowę chodzi.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proces: Option<String>,
    pub folder: String,
    /// Dokąd dzwonić. Program trzyma to tylko w pamięci.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skrzynka: Option<Skrzynka>,
    /// Przy `Wiadomosc`: napisał to człowiek, a nie dzwonek Przesmyku. Treści wiadomości nie przekazujemy.
    #[serde(default)]
    pub czlowiek: bool,
    /// Przy `Start`: skąd się wzięła, słowem Claude Code. „fork” znaczy nowy numer i całą treść innej rozmowy.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub zrodlo: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum ZdarzenieRozmowy {
    /// SessionStart
    Start,
    /// UserPromptSubmit: Claude zaczyna pracować
    Wiadomosc,
    /// Stop: Claude skończył i czeka
    Spokoj,
    /// SessionEnd
    Koniec,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct Skrzynka {
    pub gniazdo: String,
    pub zeton: String,
}

impl std::fmt::Debug for Skrzynka {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Skrzynka(…)") // żeton nie może trafić do dziennika
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "co", rename_all = "snake_case")]
pub enum Odpowiedz {
    Dobrze {
        /// Zdanie, które zaczep dopisze do wiadomości człowieka, gdy coś czeka na tę rozmowę.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        dopisz: Option<String>,
    },
    Wynik {
        tekst: String,
        blad: bool,
    },
    Kim {
        wersja: String,
    },
    Blad {
        opis: String,
    },
}

/// Argumenty narzędzi, takie same w serwerze MCP i w silniku.
pub mod narzedzia {
    use serde::{Deserialize, Serialize};

    pub const ZNAJOMI: &str = "przesmyk_znajomi";
    pub const ZAPYTAJ: &str = "przesmyk_zapytaj";
    pub const LISTY: &str = "przesmyk_listy";
    pub const ODPOWIEDZ: &str = "przesmyk_odpowiedz";
    pub const WYSLIJ_PLIK: &str = "przesmyk_wyslij_plik";
    pub const STAN: &str = "przesmyk_stan";

    /// Tyle najdłużej czeka `przesmyk_zapytaj`, zanim odda sam numer pytania.
    pub const CZEKANIE_S: u64 = 60;

    #[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
    pub struct Zapytaj {
        /// Imię znajomego albo jego kod, gdy dwie osoby mają to samo imię.
        pub komu: String,
        pub tekst: String,
        #[serde(default)]
        pub pliki: Vec<String>,
    }
    #[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
    pub struct Listy {
        /// Pusty: wszystko, co czeka na tę rozmowę. Podany: jeden list, także już czytany.
        #[serde(default)]
        pub numer: Option<String>,
    }
    #[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
    pub struct Odpowiedz {
        pub numer: String,
        pub tekst: String,
    }
    #[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
    pub struct WyslijPlik {
        pub komu: String,
        pub sciezka: String,
    }
}

// ---------------------------------------------------------------- strona Claude Code

/// Proste, blokujące połączenie dla krótko żyjących programów.
pub struct Klient {
    plik: BufReader<File>,
    pid: u32,
}

impl Klient {
    /// Gdy program nie działa, wraca od razu z błędem `NotFound`. Na zajęty potok czeka najwyżej `ile`.
    pub fn polacz(nazwa: &str, ile: Duration) -> io::Result<Self> {
        let koniec = Instant::now() + ile;
        let f = loop {
            // Serwer nie dostaje prawa działania w naszym imieniu
            match OpenOptions::new().read(true).write(true).security_qos_flags(SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION).open(nazwa)
            {
                Ok(f) => break f,
                Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && Instant::now() < koniec => {
                    std::thread::sleep(Duration::from_millis(5));
                }
                Err(e) => return Err(e),
            }
        };
        // Potok o naszej nazwie mógł założyć ktoś inny. Żetonu rozmowy nie oddajemy nikomu poza własnym kontem.
        let mut pid = 0;
        // SAFETY: uchwyt pochodzi z otwartego pliku i żyje przez cały czas wywołania.
        let ok = unsafe { GetNamedPipeServerProcessId(f.as_raw_handle() as HANDLE, &mut pid) };
        let nasz = ok != 0 && sid_procesu(pid).ok() == moj_sid().ok();
        if !nasz {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "potok należy do innego konta"));
        }
        Ok(Self { plik: BufReader::new(f), pid })
    }

    /// Znak programu po drugiej stronie, do sprawdzenia przez [`zyje`]. `None`: już go nie ma.
    pub fn znak(&self) -> Option<String> {
        znak_procesu(self.pid)
    }

    pub fn wyslij(&mut self, p: &Prosba) -> io::Result<()> {
        let mut b = serde_json::to_vec(p)?;
        b.push(b'\n');
        self.plik.get_mut().write_all(&b)
    }

    pub fn odbierz(&mut self) -> io::Result<Odpowiedz> {
        let mut b = vec![];
        self.plik.by_ref().take(MAX_LINIA as u64).read_until(b'\n', &mut b)?;
        if b.last() != Some(&b'\n') {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(serde_json::from_slice(&b)?)
    }

    pub fn zapytaj(&mut self, p: &Prosba) -> io::Result<Odpowiedz> {
        self.wyslij(p)?;
        self.odbierz()
    }
}

// ---------------------------------------------------------------- strona programu

/// Kolejne okienko potoku, dostępne tylko dla tego konta Windows i tylko z tego komputera.
/// `pierwsze` nie uda się, gdy potok o tej nazwie już istnieje, więc nikt nie podstawi swojego.
pub fn serwer(nazwa: &str, pierwsze: bool) -> Result<NamedPipeServer> {
    let sddl: Vec<u16> = format!("D:P(A;;GA;;;{})\0", moj_sid()?).encode_utf16().collect();
    let mut opis = std::ptr::null_mut();
    // SAFETY: tekst jest zakończony zerem, a opis zwalniamy po utworzeniu potoku, który robi własną kopię.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut opis, std::ptr::null_mut()) == 0 {
            bail!("uprawnienia potoku: {}", io::Error::last_os_error());
        }
        let mut sa =
            SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: opis, bInheritHandle: 0 };
        let s = ServerOptions::new()
            .first_pipe_instance(pierwsze)
            .reject_remote_clients(true)
            .create_with_security_attributes_raw(nazwa, &raw mut sa as _);
        LocalFree(opis as _);
        Ok(s?)
    }
}

/// `None`: druga strona się rozłączyła.
pub async fn czytaj_linie<T: for<'a> Deserialize<'a>>(r: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Option<T>> {
    let mut b = vec![];
    r.take(MAX_LINIA as u64).read_until(b'\n', &mut b).await?;
    match b.last() {
        None => Ok(None),
        Some(b'\n') => Ok(Some(serde_json::from_slice(&b)?)),
        Some(_) => Err(io::ErrorKind::UnexpectedEof.into()),
    }
}

pub async fn pisz_linie(w: &mut (impl AsyncWrite + Unpin), t: &impl Serialize) -> io::Result<()> {
    let mut b = serde_json::to_vec(t)?;
    b.push(b'\n');
    w.write_all(&b).await?;
    w.flush().await
}

// ---------------------------------------------------------------- czyje to konto

pub fn moj_sid() -> Result<String> {
    // SAFETY: uchwyt własnego procesu jest zawsze ważny i nie wymaga zamykania.
    unsafe { sid_z_procesu(GetCurrentProcess()) }
}

pub fn sid_procesu(pid: u32) -> Result<String> {
    // SAFETY: uchwyt zamykamy zaraz po odczycie.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            bail!("nie widzę procesu: {}", io::Error::last_os_error());
        }
        let s = sid_z_procesu(p);
        CloseHandle(p);
        s
    }
}

/// # Safety
/// `proces` musi być ważnym uchwytem z prawem odczytu informacji.
unsafe fn sid_z_procesu(proces: HANDLE) -> Result<String> {
    // SAFETY: rozmiar bufora podaje sam Windows, a tekst zwalniamy przez LocalFree po skopiowaniu.
    unsafe {
        let mut zeton = std::ptr::null_mut();
        if OpenProcessToken(proces, TOKEN_QUERY, &mut zeton) == 0 {
            bail!("nie widzę konta procesu: {}", io::Error::last_os_error());
        }
        let mut ile = 0;
        GetTokenInformation(zeton, TokenUser, std::ptr::null_mut(), 0, &mut ile);
        // u64, bo struktura zaczyna się od wskaźnika i musi być wyrównana
        let mut bufor = vec![0u64; (ile as usize).div_ceil(8).max(1)];
        let ok = GetTokenInformation(zeton, TokenUser, bufor.as_mut_ptr() as _, ile, &mut ile);
        CloseHandle(zeton);
        if ok == 0 {
            bail!("nie widzę konta procesu: {}", io::Error::last_os_error());
        }
        let u = &*(bufor.as_ptr() as *const TOKEN_USER);
        let mut t = std::ptr::null_mut();
        if ConvertSidToStringSidW(u.User.Sid, &mut t) == 0 {
            bail!("nie widzę konta procesu: {}", io::Error::last_os_error());
        }
        let n = (0..).take_while(|&i| *t.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(t, n));
        LocalFree(t as _);
        Ok(s)
    }
}

// ---------------------------------------------------------------- który to proces

/// Znak procesu: numer i chwila startu, bo same numery Windows rozdaje od nowa.
pub fn znak_procesu(pid: u32) -> Option<String> {
    Some(format!("{pid}-{}", start_procesu(pid)?))
}

pub fn start_procesu(pid: u32) -> Option<u64> {
    // SAFETY: uchwyt sprawdzamy i zamykamy zaraz po odczycie
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if p.is_null() {
            return None;
        }
        let s = start_z_uchwytu(p);
        CloseHandle(p);
        s
    }
}

/// Czy proces o tym znaku dalej działa. Gdy nie da się tego sprawdzić, przyjmujemy, że tak.
pub fn zyje(znak: &str) -> bool {
    let Some((pid, start)) = znak.split_once('-').and_then(|(p, s)| Some((p.parse().ok()?, s.parse::<u64>().ok()?))) else {
        return true;
    };
    // SAFETY: uchwyt sprawdzamy i zamykamy zaraz po odczycie
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
        if p.is_null() {
            return GetLastError() != ERROR_INVALID_PARAMETER;
        }
        // Zakończony proces zostaje widoczny, dopóki ktoś trzyma jego uchwyt
        let dziala = start_z_uchwytu(p) == Some(start) && WaitForSingleObject(p, 0) == WAIT_TIMEOUT;
        CloseHandle(p);
        dziala
    }
}

/// # Safety
/// `proces` musi być ważnym uchwytem z prawem odczytu informacji.
unsafe fn start_z_uchwytu(proces: HANDLE) -> Option<u64> {
    // SAFETY: wszystkie cztery wskaźniki prowadzą do żywych zmiennych
    unsafe {
        let mut t: [FILETIME; 4] = std::mem::zeroed();
        let [start, koniec, jadro, uzytkownik] = &mut t;
        let ok = GetProcessTimes(proces, start, koniec, jadro, uzytkownik) != 0;
        ok.then(|| u64::from(t[0].dwHighDateTime) << 32 | u64::from(t[0].dwLowDateTime))
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::Nr;

    #[test]
    fn widac_ze_proces_sie_skonczyl() {
        use std::process::{Command, Stdio};
        let mut p = Command::new("cmd.exe").args(["/c", "pause"]).stdin(Stdio::piped()).stdout(Stdio::null()).spawn().unwrap();
        let znak = znak_procesu(p.id()).unwrap();
        assert!(zyje(&znak) && zyje("coś innego"));
        let (pid, start) = znak.split_once('-').unwrap();
        assert!(!zyje(&format!("{pid}-{}", start.parse::<u64>().unwrap() - 1)), "ten sam numer, ale inny program");
        p.kill().unwrap();
        p.wait().unwrap();
        assert!(!zyje(&znak), "uchwyt jest jeszcze otwarty, a programu już nie ma");
    }

    #[test]
    fn sid_wyglada_jak_sid() {
        let s = moj_sid().unwrap();
        assert!(s.starts_with("S-1-"), "{s}");
        assert_eq!(s, sid_procesu(std::process::id()).unwrap());
    }

    #[test]
    fn zeton_nie_trafia_do_dziennika() {
        let p = Prosba::Rozmowa(Rozmowa {
            zdarzenie: ZdarzenieRozmowy::Start,
            sesja: "s".into(),
            proces: None,
            folder: "f".into(),
            skrzynka: Some(Skrzynka { gniazdo: "tajne-gniazdo".into(), zeton: "tajny-zeton".into() }),
            czlowiek: false,
            zrodlo: None,
        });
        assert!(!format!("{p:?}").contains("tajn"));
        assert_eq!(serde_json::from_str::<Prosba>(&serde_json::to_string(&p).unwrap()).unwrap(), p);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn rozmowa_przez_potok() {
        let nazwa = format!(r"\\.\pipe\przesmyk-proba-{}", Nr::losowy());
        assert_eq!(Klient::polacz(&nazwa, Duration::ZERO).err().unwrap().kind(), io::ErrorKind::NotFound, "brak programu widać od razu");

        let s = serwer(&nazwa, true).unwrap();
        assert!(serwer(&nazwa, true).is_err(), "drugi program nie może podstawić się pod ten sam potok");
        let n2 = nazwa.clone();
        let klient = tokio::task::spawn_blocking(move || {
            let mut k = Klient::polacz(&n2, Duration::from_secs(2)).unwrap();
            let a = k.zapytaj(&Prosba::Kim).unwrap();
            let dlugi = "ż\n".repeat(100_000);
            let b = k
                .zapytaj(&Prosba::Narzedzie {
                    sesja: "s".into(),
                    proces: None,
                    folder: "f".into(),
                    nazwa: "n".into(),
                    argumenty: serde_json::json!({ "tekst": dlugi }),
                })
                .unwrap();
            (a, b)
        });
        s.connect().await.unwrap();
        let (r, mut w) = tokio::io::split(s);
        let mut r = tokio::io::BufReader::new(r);
        assert_eq!(czytaj_linie::<Prosba>(&mut r).await.unwrap(), Some(Prosba::Kim));
        pisz_linie(&mut w, &Odpowiedz::Kim { wersja: "1".into() }).await.unwrap();
        let Some(Prosba::Narzedzie { argumenty, .. }) = czytaj_linie(&mut r).await.unwrap() else { panic!() };
        pisz_linie(&mut w, &Odpowiedz::Wynik { tekst: argumenty["tekst"].as_str().unwrap().len().to_string(), blad: false }).await.unwrap();
        let (a, b) = klient.await.unwrap();
        assert_eq!(a, Odpowiedz::Kim { wersja: "1".into() });
        assert_eq!(b, Odpowiedz::Wynik { tekst: "300000".into(), blad: false });
    }
}
