//! Tożsamość komputera: klucz Przesmyku i podpisany nim aktualny punkt iroh.
//!
//! Klucz Przesmyku nigdy się nie zmienia, bo do niego przywiązane są kod i zgody znajomych.
//! Klucze iroh („dom” i „drzwi”) są osobne, więc zmiana biblioteki sieciowej nie zrywa znajomości.

use std::{fs, io::Write, path::Path};

use anyhow::{Context, Result, bail, ensure};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
};

use crate::{DOBA_MS, Klucz};

/// Podpis punktu jest świeży przy każdym połączeniu, więc nie musi żyć długo.
const WAZNOSC_MS: i64 = 30 * DOBA_MS;
/// O tyle mogą się różnić zegary dwóch komputerów.
const LUZ_ZEGARA_MS: i64 = DOBA_MS;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Punkt {
    /// Bezpośredni, znają go tylko sparowani.
    Dom,
    /// Dla nieznajomych, działa wyłącznie przez przekaźnik.
    Drzwi,
}

/// „Ten punkt iroh należy do mnie”, podpisane kluczem Przesmyku.
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct PunktPodpisany {
    pub klucz: Klucz,
    pub ktory: Punkt,
    pub punkt: Klucz,
    /// Rośnie, gdy zmienia się klucz iroh. Starszego numeru niż już znany nie przyjmujemy.
    pub wersja: u64,
    pub wydany: i64,
    pub wazny_do: i64,
    pub podpis: String,
}

#[derive(Error, Debug, PartialEq, Eq)]
pub enum BladPunktu {
    #[error("podpis się nie zgadza")]
    Podpis,
    #[error("podpis stracił ważność albo zegar jednego z komputerów jest źle ustawiony")]
    Czas,
}

impl PunktPodpisany {
    fn do_podpisu(&self) -> Vec<u8> {
        let mut b = b"przesmyk/punkt/1".to_vec();
        b.extend_from_slice(self.klucz.bajty());
        b.push(match self.ktory {
            Punkt::Dom => 1,
            Punkt::Drzwi => 2,
        });
        b.extend_from_slice(self.punkt.bajty());
        b.extend_from_slice(&self.wersja.to_le_bytes());
        b.extend_from_slice(&self.wydany.to_le_bytes());
        b.extend_from_slice(&self.wazny_do.to_le_bytes());
        b
    }

    pub fn sprawdz(&self, teraz: i64) -> Result<(), BladPunktu> {
        let klucz = VerifyingKey::from_bytes(self.klucz.bajty()).map_err(|_| BladPunktu::Podpis)?;
        let b = data_encoding::HEXLOWER.decode(self.podpis.as_bytes()).map_err(|_| BladPunktu::Podpis)?;
        let podpis = Signature::from_slice(&b).map_err(|_| BladPunktu::Podpis)?;
        klucz.verify_strict(&self.do_podpisu(), &podpis).map_err(|_| BladPunktu::Podpis)?;
        // Odejmowanie na liczbach z sieci: nasycone, żeby skrajne wartości nie wywróciły programu
        if self.wazny_do.saturating_add(LUZ_ZEGARA_MS) < teraz || self.wydany.saturating_sub(LUZ_ZEGARA_MS) > teraz {
            return Err(BladPunktu::Czas);
        }
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct Zapis {
    format: u8,
    przesmyk: Klucz,
    dom: Klucz,
    drzwi: Klucz,
    wersja_punktow: u64,
}

pub struct Tozsamosc {
    przesmyk: SigningKey,
    dom: [u8; 32],
    drzwi: [u8; 32],
    wersja_punktow: u64,
}

impl Tozsamosc {
    /// Tylko w pamięci, do prób.
    pub fn losowa() -> Self {
        let k = || Klucz::losowy().0;
        Self { przesmyk: SigningKey::from_bytes(&k()), dom: k(), drzwi: k(), wersja_punktow: 1 }
    }

    /// Istniejącego pliku nigdy nie zastępuje. Gdy nie da się go odczytać, oddaje błąd: nowy klucz oznaczałby
    /// nowy kod i utratę wszystkich znajomych, więc o tym decyduje człowiek.
    pub fn wczytaj_albo_utworz(plik: &Path) -> Result<Self> {
        match fs::read(plik) {
            Ok(b) => Self::odczytaj(&b).with_context(|| {
                "Nie mogę odczytać klucza tego komputera. Mógł zostać skopiowany z innego konta Windows albo uszkodzony."
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let t = Self::losowa();
                t.zapisz(plik).context("Nie mogę zapisać klucza tego komputera.")?;
                Ok(t)
            }
            Err(e) => Err(e).context("Nie mogę otworzyć klucza tego komputera."),
        }
    }

    fn odczytaj(b: &[u8]) -> Result<Self> {
        let z: Zapis = serde_json::from_slice(&dpapi(b, false)?)?;
        ensure!(z.format == 1, "klucz zapisała nowsza wersja programu");
        Ok(Self { przesmyk: SigningKey::from_bytes(&z.przesmyk.0), dom: z.dom.0, drzwi: z.drzwi.0, wersja_punktow: z.wersja_punktow })
    }

    fn zapisz(&self, plik: &Path) -> Result<()> {
        let z = Zapis {
            format: 1,
            przesmyk: Klucz(self.przesmyk.to_bytes()),
            dom: Klucz(self.dom),
            drzwi: Klucz(self.drzwi),
            wersja_punktow: self.wersja_punktow,
        };
        let b = dpapi(&serde_json::to_vec(&z)?, true)?;
        if let Some(f) = plik.parent() {
            fs::create_dir_all(f)?;
        }
        // Najpierw obok i na pewno na dysk, dopiero potem właściwa nazwa
        let obok = plik.with_extension("nowy");
        let mut f = fs::File::create(&obok)?;
        f.write_all(&b)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&obok, plik)?;
        Ok(())
    }

    pub fn klucz(&self) -> Klucz {
        Klucz(self.przesmyk.verifying_key().to_bytes())
    }
    pub fn sekret(&self, ktory: Punkt) -> &[u8; 32] {
        match ktory {
            Punkt::Dom => &self.dom,
            Punkt::Drzwi => &self.drzwi,
        }
    }
    /// Klucz publiczny punktu iroh.
    pub fn punkt(&self, ktory: Punkt) -> Klucz {
        Klucz(SigningKey::from_bytes(self.sekret(ktory)).verifying_key().to_bytes())
    }
    pub fn podpisz_punkt(&self, ktory: Punkt, teraz: i64) -> PunktPodpisany {
        let mut p = PunktPodpisany {
            klucz: self.klucz(),
            ktory,
            punkt: self.punkt(ktory),
            wersja: self.wersja_punktow,
            wydany: teraz,
            wazny_do: teraz + WAZNOSC_MS,
            podpis: String::new(),
        };
        p.podpis = data_encoding::HEXLOWER.encode(&self.przesmyk.sign(&p.do_podpisu()).to_bytes());
        p
    }
    /// Podpis dowolnej treści z nazwą celu, żeby podpis z jednego miejsca nie pasował w innym.
    pub fn podpisz(&self, cel: &str, tresc: &[u8]) -> [u8; 64] {
        self.przesmyk.sign(&z_celem(cel, tresc)).to_bytes()
    }
}

pub fn sprawdz_podpis(klucz: &Klucz, cel: &str, tresc: &[u8], podpis: &[u8]) -> bool {
    let (Ok(k), Ok(p)) = (VerifyingKey::from_bytes(klucz.bajty()), Signature::from_slice(podpis)) else { return false };
    k.verify_strict(&z_celem(cel, tresc), &p).is_ok()
}

fn z_celem(cel: &str, tresc: &[u8]) -> Vec<u8> {
    [b"przesmyk/podpis/1\0".as_slice(), cel.as_bytes(), b"\0", tresc].concat()
}

/// Ochrona Windows: plik otworzy tylko to samo konto na tym samym komputerze.
fn dpapi(b: &[u8], zamknij: bool) -> Result<Vec<u8>> {
    const SOL: &[u8] = b"przesmyk/tozsamosc/1";
    let blob = |b: &[u8]| CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as *mut u8 };
    let (we, sol) = (blob(b), blob(SOL));
    let mut wy = CRYPT_INTEGER_BLOB { cbData: 0, pbData: std::ptr::null_mut() };
    let nic = std::ptr::null_mut();
    // SAFETY: Windows tylko czyta `we` i `sol`, a wynik zwalniamy przez LocalFree po skopiowaniu.
    unsafe {
        let ok = if zamknij {
            CryptProtectData(&we, std::ptr::null(), &sol, nic, std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut wy)
        } else {
            CryptUnprotectData(&we, std::ptr::null_mut(), &sol, nic, std::ptr::null(), CRYPTPROTECT_UI_FORBIDDEN, &mut wy)
        };
        if ok == 0 {
            bail!("ochrona danych Windows: {}", std::io::Error::last_os_error());
        }
        let v = std::slice::from_raw_parts(wy.pbData, wy.cbData as usize).to_vec();
        LocalFree(wy.pbData as _);
        Ok(v)
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::teraz_ms;

    #[test]
    fn zapis_na_dysku_wraca_taki_sam_i_nie_jest_jawny() {
        let f = std::env::temp_dir().join(format!("przesmyk-toz-{}", Klucz::losowy().krotko()));
        let plik = f.join("gleboko").join("tozsamosc.bin");
        let a = Tozsamosc::wczytaj_albo_utworz(&plik).unwrap();
        let b = Tozsamosc::wczytaj_albo_utworz(&plik).unwrap();
        assert_eq!(a.klucz(), b.klucz());
        assert_eq!(a.punkt(Punkt::Dom), b.punkt(Punkt::Dom));
        assert_ne!(a.punkt(Punkt::Dom), a.punkt(Punkt::Drzwi));
        let surowe = fs::read(&plik).unwrap();
        let hex = data_encoding::HEXLOWER.encode(a.sekret(Punkt::Dom));
        assert!(!surowe.windows(hex.len()).any(|w| w == hex.as_bytes()) && !surowe.windows(32).any(|w| w == a.sekret(Punkt::Dom)));

        // Uszkodzony plik to błąd, a nie po cichu nowy klucz
        fs::write(&plik, &surowe[..surowe.len() - 3]).unwrap();
        assert!(Tozsamosc::wczytaj_albo_utworz(&plik).is_err());
        assert_eq!(fs::read(&plik).unwrap().len(), surowe.len() - 3, "nie wolno ruszyć pliku, którego nie rozumiemy");
        fs::remove_dir_all(f).unwrap();
    }

    #[test]
    fn podpis_punktu() {
        let (t, teraz) = (Tozsamosc::losowa(), teraz_ms());
        let p = t.podpisz_punkt(Punkt::Dom, teraz);
        assert_eq!(p.sprawdz(teraz), Ok(()));
        for zepsuj in [
            |p: &mut PunktPodpisany| p.punkt = Klucz::losowy(),
            |p: &mut PunktPodpisany| p.wersja += 1,
            |p: &mut PunktPodpisany| p.wazny_do += 1,
            |p: &mut PunktPodpisany| p.wydany -= 1,
            |p: &mut PunktPodpisany| p.ktory = Punkt::Drzwi,
            |p: &mut PunktPodpisany| p.klucz = Tozsamosc::losowa().klucz(),
            |p: &mut PunktPodpisany| p.podpis = "zz".into(),
        ] {
            let mut x = p.clone();
            zepsuj(&mut x);
            assert_eq!(x.sprawdz(teraz), Err(BladPunktu::Podpis), "{x:?}");
        }
        assert_eq!(p.sprawdz(teraz + 32 * DOBA_MS), Err(BladPunktu::Czas));
        assert_eq!(p.sprawdz(teraz - 2 * DOBA_MS), Err(BladPunktu::Czas));
        assert_eq!(p.sprawdz(teraz + 30 * DOBA_MS), Ok(()));
    }

    #[test]
    fn podpis_z_innego_celu_nie_pasuje() {
        let t = Tozsamosc::losowa();
        let p = t.podpisz("wizytowka", b"abc");
        assert!(sprawdz_podpis(&t.klucz(), "wizytowka", b"abc", &p));
        assert!(!sprawdz_podpis(&t.klucz(), "inny", b"abc", &p));
        assert!(!sprawdz_podpis(&t.klucz(), "wizytowka", b"abd", &p));
        assert!(!sprawdz_podpis(&Tozsamosc::losowa().klucz(), "wizytowka", b"abc", &p));
        assert!(!sprawdz_podpis(&t.klucz(), "wizytowka", b"abc", &p[..63]));
    }
}
