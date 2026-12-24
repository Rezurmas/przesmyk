//! Czy zapora Windows ma włączoną regułę, która blokuje ten program. Tylko czyta, niczego nie zmienia.

use std::{path::Path, sync::OnceLock};

use windows::{
    Win32::{
        Foundation::S_OK,
        NetworkManagement::WindowsFirewall::{
            INetFwPolicy2, INetFwRule, NET_FW_ACTION_BLOCK, NET_FW_IP_PROTOCOL_ANY, NET_FW_IP_PROTOCOL_UDP, NET_FW_RULE_DIR_IN,
            NetFwPolicy2,
        },
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoIncrementMTAUsage, IDispatch},
            Ole::IEnumVARIANT,
            Variant::VARIANT,
        },
    },
    core::{Interface, Result},
};

/// Włącza COM dla wątków, które same tego nie zrobiły, i nigdy go nie wyłącza. Biblioteka sieciowa też korzysta z COM
/// z cudzych wątków, a `CoUninitialize` po naszym sprawdzeniu zabrałoby go jej w środku pracy i wywróciło program.
fn wlacz_com() -> Result<()> {
    static WLACZONY: OnceLock<Result<()>> = OnceLock::new();
    // SAFETY: funkcja nie ma warunków, a licznik celowo zostaje podniesiony do końca programu.
    WLACZONY.get_or_init(|| unsafe { CoIncrementMTAUsage() }.map(drop)).clone()
}

/// Kilkaset reguł, więc nie na wątku, na którym ktoś czeka.
pub fn blokuje_nas() -> Result<bool> {
    let Ok(program) = std::env::current_exe() else { return Ok(false) };
    blokuje(&program)
}

fn blokuje(program: &Path) -> Result<bool> {
    let program = ujednolic(&program.to_string_lossy());
    wlacz_com()?;
    // SAFETY: zwykłe wywołania COM na obiektach, które żyją do końca funkcji.
    unsafe {
        let polityka: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_INPROC_SERVER)?;
        let profile = polityka.CurrentProfileTypes()?;
        let reguly: IEnumVARIANT = polityka.Rules()?._NewEnum()?.cast()?;
        loop {
            let mut nastepna = [VARIANT::default()];
            let mut ile = 0;
            if reguly.Next(&mut nastepna, &mut ile) != S_OK || ile == 0 {
                return Ok(false);
            }
            // Reguła, której nie da się odczytać, nie może zasłonić następnych.
            if let Ok(r) = IDispatch::try_from(&nastepna[0]).and_then(|d| d.cast::<INetFwRule>())
                && pasuje(&r, &program, profile).unwrap_or(false)
            {
                return Ok(true);
            }
        }
    }
}

/// # Safety
/// COM musi być włączony na tym wątku.
unsafe fn pasuje(r: &INetFwRule, program: &str, profile: i32) -> Result<bool> {
    // SAFETY: odczyt własności istniejącego obiektu.
    unsafe {
        let protokol = r.Protocol()?;
        Ok(r.Action()? == NET_FW_ACTION_BLOCK
            && r.Direction()? == NET_FW_RULE_DIR_IN
            && r.Enabled()?.as_bool()
            && r.Profiles()? & profile != 0
            && (protokol == NET_FW_IP_PROTOCOL_UDP.0 || protokol == NET_FW_IP_PROTOCOL_ANY.0)
            && ujednolic(&r.ApplicationName()?.to_string()) == program)
    }
}

/// Zapora trzyma ścieżki z różną wielkością liter i czasem ze zmiennymi w rodzaju `%ProgramFiles%`.
fn ujednolic(sciezka: &str) -> String {
    let mut s = sciezka.replace('/', "\\");
    if let Some((zmienna, reszta)) = s.strip_prefix('%').and_then(|x| x.split_once('%'))
        && let Ok(wartosc) = std::env::var(zmienna)
    {
        s = wartosc + reszta;
    }
    s.strip_prefix(r"\\?\").unwrap_or(&s).to_lowercase()
}

#[cfg(test)]
mod proby {
    use super::*;

    #[test]
    fn czyta_reguly_i_nie_zglasza_nieznanego_programu() {
        assert!(!blokuje(Path::new(r"C:\nie ma takiego programu\przesmyk-proba.exe")).expect("odczyt reguł zapory"));
    }

    #[test]
    fn sciezki_sa_porownywane_po_ujednoliceniu() {
        let dysk = std::env::var("SystemRoot").expect("Windows");
        assert_eq!(ujednolic(r"%SystemRoot%\System32\X.exe"), ujednolic(&format!(r"\\?\{dysk}\system32\x.EXE")));
    }
}
