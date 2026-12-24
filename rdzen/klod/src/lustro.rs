//! Lustro: prawdziwa kopia folderu bez haseł, kluczy i plików, które sterują Claude'em. Tylko ją widzi ograniczony Claude.

use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, Metadata},
    os::windows::{ffi::OsStrExt as _, fs::MetadataExt as _},
    path::{Component, Path, PathBuf},
};

use ignore::{DirEntry, WalkBuilder};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::{
            ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
            GetNamedSecurityInfoW, SDDL_REVISION_1, SE_FILE_OBJECT, SetNamedSecurityInfoW,
        },
        DACL_SECURITY_INFORMATION, GetSecurityDescriptorDacl, OWNER_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    },
    Storage::FileSystem::{FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_ATTRIBUTE_RECALL_ON_OPEN},
};
use wspolne::styki::BladKlod;

use crate::inny;

/// Tu trafiają pliki dołączone przez znajomego. Nazwa, której nikt nie ma w swoim projekcie.
pub const ZALACZNIKI: &str = "_zalaczniki_od_znajomego";
const MAX_PLIKOW: u64 = 20_000;
const MAX_BAJTOW: u64 = 500_000_000;
/// Dalej nie liczymy: folder i tak jest za duży, a cały dysk liczyłby się minutami.
const DOSC_LICZENIA: u64 = 200_000;

/// Czego nigdy nie kopiujemy, niezależnie od `.gitignore`. Małymi literami.
fn tajne(nazwa: &str, folder: bool) -> bool {
    let n = nazwa.to_lowercase();
    if folder {
        return matches!(
            &*n,
            ".git" | ".hg" | ".svn" | ".claude" | ".ssh" | ".aws" | ".azure" | ".gcloud" | ".gnupg" | ".kube" | ".docker" | ".terraform"
                | "node_modules" | ".venv" | "venv" | "__pycache__" | "secrets" | ".secrets"
        );
    }
    let koncowka = n.rsplit_once('.').map_or("", |(_, k)| k);
    n.starts_with(".env")
        || matches!(koncowka, "env" | "pem" | "key" | "pfx" | "p12" | "ppk" | "jks" | "keystore" | "kdbx" | "kdb" | "ovpn" | "tfstate" | "tfvars" | "asc" | "gpg")
        || ["id_rsa", "id_dsa", "id_ecdsa", "id_ed25519", "credentials", "secrets", "secret.", "client_secret", "service-account", "service_account"]
            .iter()
            .any(|p| n.starts_with(p))
        || matches!(
            &*n,
            "claude.md" | "claude.local.md" | "agents.md" | ".mcp.json" | ".npmrc" | ".pypirc" | ".netrc" | "_netrc" | ".git-credentials"
                | ".htpasswd" | ".pgpass" | "wp-config.php" | "terraform.tfstate.backup" | ".yarnrc.yml"
        )
}

/// Dowiązania prowadzą poza folder, a plik leżący tylko w chmurze trzeba by dopiero ściągnąć.
fn pomijany(nazwa: &OsStr, m: &Metadata) -> bool {
    const CHMURA: u32 = FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS | FILE_ATTRIBUTE_RECALL_ON_OPEN;
    m.is_symlink() || tajne(&nazwa.to_string_lossy(), m.is_dir()) || m.file_attributes() & CHMURA != 0
}

struct Plik {
    skad: PathBuf,
    dokad: PathBuf,
    bajty: u64,
    zmiana: u64,
}

pub fn przygotuj(korzen: &Path, cel: &Path, zrodlo: &Path, zalaczniki: &[PathBuf]) -> Result<(), BladKlod> {
    if !zrodlo.is_dir() {
        return Err(BladKlod::BrakFolderu);
    }
    let mut pliki = vec![];
    let mut razem = (0u64, 0u64);
    zbierz(zrodlo, cel, &mut pliki, &mut razem);
    for (i, z) in zalaczniki.iter().enumerate() {
        // Osobny numer, bo dwa załączniki mogą mieć tę samą nazwę
        let pod = cel.join(ZALACZNIKI).join((i + 1).to_string());
        let nazwa = z.file_name().unwrap_or(OsStr::new("plik"));
        match fs::symlink_metadata(z) {
            Ok(m) if m.is_dir() => zbierz(z, &pod.join(nazwa), &mut pliki, &mut razem),
            Ok(m) if !pomijany(nazwa, &m) => dodaj(z.clone(), pod.join(nazwa), &m, &mut pliki, &mut razem),
            _ => {}
        }
    }
    if razem.0 > MAX_PLIKOW || razem.1 > MAX_BAJTOW {
        return Err(BladKlod::ZaDuzyFolder { plikow: razem.0, mb: razem.1 / 1_000_000 });
    }
    let nie_da_sie = |e: std::io::Error| inny("Nie udało się przygotować kopii folderu.", e);
    zabezpiecz(korzen).map_err(nie_da_sie)?;
    fs::create_dir_all(cel).map_err(nie_da_sie)?;
    let maja_byc: HashSet<PathBuf> = pliki.iter().map(|p| male(&p.dokad)).collect();
    posprzataj(cel, &maja_byc);
    let mut pominiete = 0u32;
    for p in &pliki {
        if !dograj(p) {
            pominiete += 1;
        }
    }
    if pominiete > 0 {
        tracing::info!(pominiete, "plików nie dało się skopiować do lustra");
    }
    Ok(())
}

pub fn usun(cel: &Path) {
    if let Err(e) = fs::remove_dir_all(cel)
        && e.kind() != std::io::ErrorKind::NotFound
    {
        tracing::warn!(blad = %e, "nie mogę usunąć lustra");
    }
}

fn zbierz(zrodlo: &Path, cel: &Path, pliki: &mut Vec<Plik>, razem: &mut (u64, u64)) {
    let wolno = |e: &DirEntry| e.depth() == 0 || e.metadata().is_ok_and(|m| !pomijany(e.file_name(), &m));
    let chod = WalkBuilder::new(zrodlo)
        .hidden(false) // ukryte pliki też należą do projektu, tajne wycinamy sami
        .ignore(false)
        .require_git(false)
        .follow_links(false)
        .filter_entry(wolno)
        .build();
    for e in chod.flatten() {
        let (Ok(m), Ok(wzgledna)) = (e.metadata(), e.path().strip_prefix(zrodlo)) else { continue };
        if !m.is_file() || !wzgledna.components().all(|c| matches!(c, Component::Normal(_))) {
            continue;
        }
        dodaj(e.path().to_owned(), cel.join(wzgledna), &m, pliki, razem);
        if razem.0 >= DOSC_LICZENIA {
            return;
        }
    }
}

fn dodaj(skad: PathBuf, dokad: PathBuf, m: &Metadata, pliki: &mut Vec<Plik>, razem: &mut (u64, u64)) {
    *razem = (razem.0 + 1, razem.1.saturating_add(m.len()));
    if razem.0 <= MAX_PLIKOW {
        pliki.push(Plik { skad, dokad, bajty: m.len(), zmiana: m.last_write_time() });
    }
}

fn male(p: &Path) -> PathBuf {
    p.to_string_lossy().to_lowercase().into()
}

/// Usuwa z lustra to, czego nie ma już w folderze, i zostawia resztę, żeby dograć tylko zmiany.
fn posprzataj(folder: &Path, maja_byc: &HashSet<PathBuf>) -> bool {
    let mut pusty = true;
    for e in fs::read_dir(folder).into_iter().flatten().flatten() {
        let p = e.path();
        let zostaje = match e.metadata() {
            Ok(m) if m.is_dir() => !posprzataj(&p, maja_byc),
            Ok(_) => maja_byc.contains(&male(&p)),
            Err(_) => false,
        };
        if zostaje {
            pusty = false;
        } else {
            let _ = fs::remove_file(&p).or_else(|_| fs::remove_dir(&p));
        }
    }
    pusty
}

fn dograj(p: &Plik) -> bool {
    if fs::metadata(&p.dokad).is_ok_and(|m| m.is_file() && m.len() == p.bajty && m.last_write_time() == p.zmiana) {
        return true;
    }
    let kopiuj = || -> std::io::Result<()> {
        if let Some(f) = p.dokad.parent() {
            fs::create_dir_all(f)?;
        }
        let _ = fs::remove_file(&p.dokad);
        fs::copy(&p.skad, &p.dokad)?;
        let mut prawa = fs::metadata(&p.dokad)?.permissions();
        if prawa.readonly() {
            #[allow(clippy::permissions_set_readonly_false)] // w Windows to jeden znacznik pliku, a nie prawa dla wszystkich
            prawa.set_readonly(false);
            fs::set_permissions(&p.dokad, prawa)?;
        }
        Ok(())
    };
    kopiuj().is_ok()
}

fn szeroko(s: &OsStr) -> Vec<u16> {
    s.encode_wide().chain([0]).collect()
}

/// Lustro leży w miejscu wspólnym dla całego komputera, więc wstęp ma tylko to konto i system.
fn zabezpiecz(korzen: &Path) -> std::io::Result<()> {
    fs::create_dir_all(korzen)?;
    let sid = wspolne::rura::moj_sid().map_err(std::io::Error::other)?;
    let (wlasciciel, wstep) = prawa(korzen)?;
    if wlasciciel != sid {
        // Folder pod naszą nazwą założył ktoś inny, a właściciel zawsze może przywrócić sobie wstęp
        return Err(std::io::Error::other("folder lustra należy do innego konta"));
    }
    if tylko_dla_nas(&wstep, &sid) {
        return Ok(()); // ustawienie od nowa przechodzi po wszystkich plikach, a tu ich bywa dwadzieścia tysięcy
    }
    let (opis, sciezka) = (szeroko(OsStr::new(&format!("D:P(A;OICI;FA;;;{sid})(A;OICI;FA;;;SY)"))), szeroko(korzen.as_os_str()));
    let mut sd = std::ptr::null_mut();
    // SAFETY: teksty kończą się zerem i żyją do końca funkcji, a pamięć opisu zwalniamy raz, po ostatnim użyciu `dacl`
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(opis.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut()) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let (mut jest, mut domyslna, mut dacl) = (0, 0, std::ptr::null_mut());
        let kod = if GetSecurityDescriptorDacl(sd, &mut jest, &mut dacl, &mut domyslna) == 0 || jest == 0 {
            std::io::Error::last_os_error().raw_os_error().unwrap_or(1) as u32
        } else {
            let co = DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION;
            SetNamedSecurityInfoW(sciezka.as_ptr(), SE_FILE_OBJECT, co, std::ptr::null_mut(), std::ptr::null_mut(), dacl, std::ptr::null())
        };
        LocalFree(sd);
        if kod == 0 { Ok(()) } else { Err(std::io::Error::from_raw_os_error(kod as i32)) }
    }
}

fn tylko_dla_nas(wstep: &str, sid: &str) -> bool {
    let bez_dziedziczenia = wstep.split('(').next().is_some_and(|z| z.contains('P'));
    bez_dziedziczenia && wstep.matches('(').count() == 2 && [sid, "SY"].iter().all(|k| wstep.contains(&format!("(A;OICI;FA;;;{k})")))
}

/// Właściciel folderu i lista wstępu, zapisane tak, jak zapisuje je Windows.
fn prawa(p: &Path) -> std::io::Result<(String, String)> {
    let sciezka = szeroko(p.as_os_str());
    let mut sd = std::ptr::null_mut();
    // SAFETY: ścieżka kończy się zerem, a pamięć, którą przydzielił system, zwalniamy raz i po skopiowaniu tekstu
    unsafe {
        let nic = std::ptr::null_mut;
        let kod = GetNamedSecurityInfoW(
            sciezka.as_ptr(),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            nic(),
            nic(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        );
        if kod != 0 {
            return Err(std::io::Error::from_raw_os_error(kod as i32));
        }
        let tekst = |co| {
            let (mut t, mut ile) = (std::ptr::null_mut(), 0);
            if ConvertSecurityDescriptorToStringSecurityDescriptorW(sd, SDDL_REVISION_1, co, &mut t, &mut ile) == 0 {
                return Err(std::io::Error::last_os_error());
            }
            let w = String::from_utf16_lossy(std::slice::from_raw_parts(t, ile as usize));
            LocalFree(t.cast());
            Ok(w.trim_end_matches('\0').to_owned())
        };
        let w = tekst(OWNER_SECURITY_INFORMATION).and_then(|o| Ok((o.trim_start_matches("O:").to_owned(), tekst(DACL_SECURITY_INFORMATION)?)));
        LocalFree(sd);
        w
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn wstep_ma_tylko_to_konto() {
        let k = std::env::temp_dir().join(format!("przesmyk-prawa-{}", wspolne::Nr::losowy()));
        fs::create_dir_all(k.join("1")).unwrap();
        let sid = wspolne::rura::moj_sid().unwrap();
        assert!(!tylko_dla_nas(&prawa(&k).unwrap().1, &sid));
        zabezpiecz(&k).unwrap();
        let (czyj, wstep) = prawa(&k).unwrap();
        assert!(czyj == sid && tylko_dla_nas(&wstep, &sid), "{wstep}");
        // Foldery w środku dziedziczą to samo i nic więcej
        assert_eq!(prawa(&k.join("1")).unwrap().1.matches('(').count(), 2);
        zabezpiecz(&k).unwrap();
        fs::remove_dir_all(&k).unwrap();
    }
}
