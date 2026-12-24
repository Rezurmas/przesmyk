//! Mały program, który uruchamia Claude Code: `serwer` daje mu narzędzia, a `zaczep` mówi Przesmykowi, co dzieje się z rozmową.
//! Nie ma tu sieci, kluczy ani niczego, co zmienia zgody. Wszystko idzie potokiem do działającego programu.

mod proces;
mod serwer;
mod zaczep;

/// Ustawia ją program przy ograniczonym Claude, który odpowiada znajomym. To nie jest rozmowa właściciela.
const OGRANICZONY: &str = "PRZESMYK_OGRANICZONY";

fn main() {
    let mut a = std::env::args().skip(1);
    match a.next().as_deref() {
        Some("serwer") => serwer::uruchom(),
        Some("zaczep") if std::env::var_os(OGRANICZONY).is_none() => zaczep::uruchom(a.next().as_deref().unwrap_or_default()),
        _ => {}
    }
}

/// Potok programu, który należy do tego konta i do tego profilu.
fn rura() -> Option<String> {
    wspolne::profil::Profil::z_otoczenia().ok().map(|p| p.rura)
}
