//! Gdzie leżą dane i jak nazywa się potok.
//!
//! Zwykły program używa profilu bez nazwy. Do prób na jednym komputerze można uruchomić drugi, całkiem osobny:
//! własne dane, własny klucz, własny potok, własne lustro i własny folder odbioru.
//!
//! | Zmienna | Znaczenie |
//! |---|---|
//! | `PRZESMYK_PROFIL` | nazwa osobnego profilu, małe litery, cyfry i kreska |
//! | `PRZESMYK_DANE` | wszystko w jednym podanym folderze zamiast w miejscach Windows |
//! | `PRZESMYK_LUSTRO` | inne miejsce na lustro, gdy ścieżka danych zdradza nazwę użytkownika |
//! | `PRZESMYK_PETLA` | `1`: sieć tylko w obrębie tego komputera (127.0.0.1), bez pytania zapory |

use std::{
    env,
    path::{Path, PathBuf},
};

use anyhow::{Context, Result, ensure};
use windows_sys::{
    Win32::{
        Foundation::S_OK,
        System::Com::CoTaskMemFree,
        UI::Shell::{FOLDERID_Downloads, FOLDERID_LocalAppData, FOLDERID_ProgramData, SHGetKnownFolderPath},
    },
    core::GUID,
};

use crate::rura::moj_sid;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Profil {
    /// Pusta w zwykłym programie.
    pub nazwa: String,
    /// Baza, klucze, ustawienia i dziennik.
    pub dane: PathBuf,
    /// Kopie folderów dla ograniczonego Claude'a. Bez nazwy użytkownika w ścieżce.
    pub lustro: PathBuf,
    /// Tu powstaje folder z imieniem każdego znajomego.
    pub pobrane: PathBuf,
    /// Pełna nazwa potoku, `\\.\pipe\przesmyk-…`
    pub rura: String,
    pub tylko_petla: bool,
}

impl Profil {
    pub fn z_otoczenia() -> Result<Self> {
        let nazwa = env::var("PRZESMYK_PROFIL").unwrap_or_default();
        let dane = env::var_os("PRZESMYK_DANE").filter(|s| !s.is_empty()).map(PathBuf::from);
        let mut p = Self::nowy(&nazwa, dane.as_deref())?;
        if let Some(l) = env::var_os("PRZESMYK_LUSTRO").filter(|s| !s.is_empty()) {
            p.lustro = PathBuf::from(l);
        }
        p.tylko_petla = env::var("PRZESMYK_PETLA").is_ok_and(|v| v == "1");
        Ok(p)
    }

    pub fn nowy(nazwa: &str, dane: Option<&Path>) -> Result<Self> {
        ensure!(
            nazwa.len() <= 24 && nazwa.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'),
            "zła nazwa profilu: dozwolone są małe litery, cyfry i kreska"
        );
        let sid = moj_sid()?;
        let folder = if nazwa.is_empty() { "Przesmyk".to_owned() } else { format!("Przesmyk-{nazwa}") };
        let (dane, lustro, pobrane) = match dane {
            Some(d) => {
                ensure!(d.is_absolute(), "PRZESMYK_DANE musi być pełną ścieżką");
                (d.join("dane"), d.join("lustro"), d.join("pobrane"))
            }
            None => (
                znany_folder(&FOLDERID_LocalAppData)?.join(&folder),
                // Kilka osób może mieć konta na jednym komputerze, a nazwa konta nie może się tu pojawić. Wprost w ProgramData,
                // bo folder pośredni mogłoby założyć inne konto, a jego właściciel podmieni wszystko, co leży w środku.
                znany_folder(&FOLDERID_ProgramData)?.join(format!("{folder}-{}", skrot(&[&sid]))),
                znany_folder(&FOLDERID_Downloads)?.join(&folder),
            ),
        };
        let rura = format!(r"\\.\pipe\przesmyk-{}", skrot(&[&sid, &dane.to_string_lossy().to_lowercase()]));
        Ok(Self { nazwa: nazwa.to_owned(), dane, lustro, pobrane, rura, tylko_petla: false })
    }

    pub fn plik_tozsamosci(&self) -> PathBuf {
        self.dane.join("tozsamosc.bin")
    }
    pub fn plik_bazy(&self) -> PathBuf {
        self.dane.join("przesmyk.db")
    }
    pub fn folder_dziennika(&self) -> PathBuf {
        self.dane.join("dziennik")
    }
    pub fn folder_wtyczki(&self) -> PathBuf {
        self.dane.join("wtyczka")
    }
    /// Stan przesyłek. Same dane leżą w ukrytym folderze obok miejsca, do którego trafią.
    pub fn folder_przesylek(&self) -> PathBuf {
        self.dane.join("pliki")
    }
    /// Pamięć podręczna okien. Bez niej program działa tak samo.
    pub fn folder_okien(&self) -> PathBuf {
        self.dane.join("okna")
    }
}

/// Gdzie to samo lustro trzymały wersje do 0.1.1: `Przesmyk\<skrót>\lustro`. Pusto, gdy to nie jest zwykłe miejsce w ProgramData.
pub fn stare_lustro(lustro: &Path) -> Option<PathBuf> {
    let (folder, skrot) = lustro.file_name()?.to_str()?.rsplit_once('-')?;
    let nasze = folder.starts_with("Przesmyk") && skrot.len() == 16 && skrot.bytes().all(|b| b.is_ascii_hexdigit());
    nasze.then(|| lustro.with_file_name(folder).join(skrot).join("lustro"))
}

fn skrot(czesci: &[&str]) -> String {
    let mut h = blake3::Hasher::new();
    for c in czesci {
        h.update(c.as_bytes());
        h.update(&[0]);
    }
    h.finalize().to_hex()[..16].to_owned()
}

fn znany_folder(id: &GUID) -> Result<PathBuf> {
    let mut p = std::ptr::null_mut();
    // SAFETY: Windows oddaje wskaźnik na tekst zakończony zerem; zwalniamy go zaraz po skopiowaniu, także przy błędzie.
    unsafe {
        let hr = SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut p);
        let tekst = if hr == S_OK && !p.is_null() {
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)))
        } else {
            None
        };
        CoTaskMemFree(p as _);
        tekst.map(PathBuf::from).context("Windows nie podał ścieżki folderu użytkownika")
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn profile_nie_wchodza_sobie_w_droge() {
        let (a, b) = (Profil::nowy("", None).unwrap(), Profil::nowy("drugi", None).unwrap());
        assert_ne!(a.dane, b.dane);
        assert_ne!(a.rura, b.rura);
        assert_ne!(a.lustro, b.lustro);
        assert_ne!(a.pobrane, b.pobrane);
        assert_eq!(a, Profil::nowy("", None).unwrap(), "ten sam profil musi zawsze trafić w to samo miejsce");
    }

    #[test]
    fn lustro_nie_zdradza_nazwy_uzytkownika() {
        let nazwa = env::var("USERNAME").unwrap_or_default().to_lowercase();
        let l = Profil::nowy("", None).unwrap().lustro.to_string_lossy().to_lowercase();
        assert!(nazwa.len() < 3 || !l.contains(&nazwa), "{l}");
    }

    /// W samym ProgramData zwykłe konto nie zmieni nazwy cudzego folderu, a w folderze założonym przez siebie już tak.
    #[test]
    fn lustro_lezy_wprost_w_programdata() {
        for (nazwa, poczatek) in [("", "Przesmyk-"), ("drugi", "Przesmyk-drugi-")] {
            let l = Profil::nowy(nazwa, None).unwrap().lustro;
            assert_eq!(l.parent().unwrap(), znany_folder(&FOLDERID_ProgramData).unwrap(), "{l:?}");
            assert!(l.file_name().unwrap().to_string_lossy().strip_prefix(poczatek).is_some_and(|s| s.len() == 16), "{l:?}");
            assert_eq!(stare_lustro(&l).unwrap().ancestors().nth(3), l.parent());
        }
    }

    #[test]
    fn stare_miejsce_lustra() {
        let s = |l: &str| stare_lustro(Path::new(l)).map(|p| p.display().to_string());
        assert_eq!(s(r"C:\D\Przesmyk-0123456789abcdef").as_deref(), Some(r"C:\D\Przesmyk\0123456789abcdef\lustro"));
        assert_eq!(s(r"C:\D\Przesmyk-a-b-0123456789abcdef").as_deref(), Some(r"C:\D\Przesmyk-a-b\0123456789abcdef\lustro"));
        for l in [r"C:\proba\lustro", r"C:\D\Przesmyk", r"C:\D\Przesmyk-proba", r"C:\D\Inny-0123456789abcdef"] {
            assert_eq!(s(l), None);
        }
    }

    #[test]
    fn zla_nazwa_profilu() {
        for n in ["Duze", "a b", "..", "a\\b", "bardzo-dluga-nazwa-profilu-ponad-limit"] {
            assert!(Profil::nowy(n, None).is_err(), "{n}");
        }
        assert!(Profil::nowy("a", Some(Path::new("wzgledna"))).is_err());
    }
}
