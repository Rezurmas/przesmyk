//! Sprzątanie po programie, który już nie działa.

use std::{
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
    time::Duration,
};

use pliki::Miejsce;
use wspolne::{okno::Wtyczka, profil::Profil, styki::BladKlod};

/// Czego nie dało się sprzątnąć.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Zostalo {
    pub wtyczka: bool,
    pub dane: bool,
}

/// Zawsze znika wtyczka w Claude Code i kopie folderów, które czytał ograniczony Claude. Klucz, znajomi i rozmowy tylko na
/// życzenie. Pliki od znajomych zostają zawsze: leżą w Pobranych i należą do właściciela.
pub async fn odinstaluj(
    p: &Profil,
    mcp: PathBuf,
    claude: Option<PathBuf>,
    zmienne: Vec<(String, String)>,
    z_danymi: bool,
) -> Zostalo {
    let mut zostalo = Zostalo::default();
    let klod = klod::uruchom(crate::konfig_klod(p, mcp, claude, zmienne));
    // Wyłączona w Claude Code też jest dodana, a wtedy widać to tylko po naszym folderze
    if p.folder_wtyczki().exists() || klod.wtyczka().await == Wtyczka::Jest {
        zostalo.wtyczka = klod.odlacz_wtyczke().await.is_err_and(|e| !matches!(e, BladKlod::Brak));
    }
    // Także po nieudanym odłączeniu: bez tych plików Claude Code nie woła programu, którego już nie ma
    let mut foldery = vec![p.folder_wtyczki(), p.lustro.clone()];
    if z_danymi {
        // Niedokończone pliki leżą obok miejsca docelowego, a wie o nich tylko ten stan
        if let Ok((pliki, _)) = pliki::uruchom(p.folder_przesylek(), Miejsce::prawdziwe()) {
            pliki.posprzataj(vec![]).await;
        }
        foldery.push(p.dane.clone());
    } else {
        foldery.push(p.folder_okien()); // sama pamięć podręczna
    }
    for f in foldery {
        zostalo.dane |= !usun(&f).await;
    }
    // Puste foldery po lustrze i pusty folder odbioru. Z zawartością Windows ich nie skasuje i o to chodzi.
    for f in p.lustro.ancestors().skip(1).take(2).chain([p.pobrane.as_path()]) {
        let _ = fs::remove_dir(f);
    }
    zostalo
}

/// Okna trzymają swoje pliki jeszcze przez chwilę po zamknięciu programu.
async fn usun(f: &Path) -> bool {
    for _ in 0..50 {
        match fs::remove_dir_all(f) {
            Err(e) if e.kind() != ErrorKind::NotFound => tokio::time::sleep(Duration::from_millis(100)).await,
            _ => return true,
        }
    }
    false
}
