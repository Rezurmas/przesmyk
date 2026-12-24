use super::{
    zla_strona::{Zly, odbiorca},
    *,
};
use crate::{protokol::OdOdbiorcy, spis::testy::wpis};

/// Nazwy, które Windows rozumie po swojemu. Żadna nie wychodzi z folderu, nie otwiera urządzenia ani nie nadpisuje innej.
#[tokio::test(flavor = "multi_thread")]
async fn nazwy_pulapki_windows() {
    let f = Folder::nowy("pulapki");
    let wpisy = vec![
        wpis(0, "CON", Some(10)),
        wpis(0, "nul.txt", Some(11)),
        wpis(0, "koniec.", Some(12)),
        wpis(0, "koniec ", Some(13)),
        wpis(0, "a:b", Some(14)),
        wpis(0, "C:", Some(15)),
        wpis(0, "faktura\u{202e}fdp.exe", Some(16)),
        wpis(0, "Raport.pdf", Some(17)),
        wpis(0, "RAPORT.PDF", Some(18)),
        wpis(0, "folder.", None),
        wpis(10, "aux", None),
        wpis(11, "LPT1.log", Some(19)),
        wpis(0, "FOLDER_", Some(20)),
        wpis(0, "bardzo długa nazwa pliku.txt", Some(21)),
        wpis(0, "BARDZO~1.TXT", Some(22)),
    ];
    let (mut b, co, cel) = odbiorca(&f, 64, &wpisy).await;
    let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 64, wpisy.clone());
    assert_eq!(z.wszystko().await, OdOdbiorcy::Cala);
    let gdzie = b.odebrana().await;
    let nazwy: Vec<_> = gdzie.iter().map(|g| g.strip_prefix(&cel).unwrap().to_str().unwrap()).collect();
    let ma_byc = [
        "_CON", "_nul.txt", "koniec_", "koniec_ (2)", "a_b", "C_", "faktura_fdp.exe", "Raport.pdf", "RAPORT (2).PDF",
        "folder_", "FOLDER_ (2)", "bardzo długa nazwa pliku.txt",
    ];
    assert_eq!(nazwy[..12], ma_byc);
    // To także krótka nazwa poprzedniego pliku, o ile ten dysk takie tworzy
    assert!(["BARDZO~1.TXT", "BARDZO~1 (2).TXT"].contains(&nazwy[12]), "{}", nazwy[12]);
    // Każdy plik ma swoją treść, więc żaden nie wszedł na miejsce innego.
    let pliki = wpisy.iter().enumerate().filter(|(_, w)| w.bajty.is_some() && w.rodzic == 0);
    for ((i, w), g) in pliki.zip(gdzie.iter().filter(|g| !g.is_dir())) {
        assert_eq!(fs::read(g).unwrap(), vec![i as u8; w.bajty.unwrap() as usize], "{}", w.nazwa);
    }
    assert_eq!(fs::read(cel.join(r"folder_\_aux\_LPT1.log")).unwrap(), [11; 19]);
    assert!(gdzie.iter().all(|g| g.metadata().is_ok()), "każdą nazwę otworzy zwykły program");
    assert_eq!(drzewo(&cel).len(), 15);
}

#[tokio::test(flavor = "multi_thread")]
async fn nazwy_wychodzace_z_folderu_odrzucaja_paczke() {
    for zla in ["..", ".", "", r"..\..\start.bat", "../x", r"\\?\C:\x", r"C:\x", "a\0b"] {
        let f = Folder::nowy("wyjscie");
        let wpisy = vec![wpis(0, "dobry", None), wpis(1, zla, Some(5))];
        let (mut b, co, cel) = odbiorca(&f, 64, &wpisy).await;
        let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 64, wpisy);
        assert_eq!(z.wszystko().await, OdOdbiorcy::ZlySpis, "{zla:?}");
        let e = b.czekaj_na("przerwana", |z| matches!(z, ZdarzeniePlikow::Przerwana { .. })).await;
        assert_eq!(e, ZdarzeniePlikow::Przerwana { nr: co.nr, blad: BladPlikow::ZlySpis });
        assert_eq!(drzewo(&cel), []);
        assert!(!f.0.join("start.bat").exists());
    }
}

/// Prawdziwe pliki, których zwykły program by nie zrobił, i ścieżka dłuższa niż 260 znaków.
#[tokio::test(flavor = "multi_thread")]
async fn dziwne_ale_prawdziwe_pliki_przechodza() {
    let f = Folder::nowy("dziwne");
    let z = crate::windows::doslowna(&f.0).unwrap().join("źródło");
    let gleboko = (0..12).fold(z.clone(), |p, i| p.join(format!("bardzo długi folder numer {i}")));
    fs::create_dir_all(&gleboko).unwrap();
    fs::write(gleboko.join("na dnie 👋.txt"), "dno").unwrap();
    fs::write(z.join("aux.txt"), "urządzenie").unwrap();
    fs::write(z.join("kropka."), "kropka").unwrap();
    let mut p = Para::nowa(&f, 1024, vec![f.0.join("źródło")]).await;
    p.wyslij(&p.lacze()).await.unwrap();
    let g = crate::windows::doslowna(&p.b.odebrana().await[0]).unwrap();
    let nazwy: Vec<_> = drzewo(&g).into_iter().filter(|(_, t)| t.is_some()).collect();
    assert_eq!(nazwy.len(), 3);
    assert!(nazwy.iter().any(|(n, t)| n.ends_with("na dnie 👋.txt") && t.as_deref() == Some(b"dno")));
    assert!(nazwy.iter().any(|(n, _)| n == "_aux.txt") && nazwy.iter().any(|(n, _)| n == "kropka_"));
}
