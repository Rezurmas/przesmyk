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

/// Paczka zaczęta w wersji 0.1.1, która zostawiała nazwy takie jak „strona.url”, kończy się także w nowszej, ale już bez takich nazw.
#[tokio::test(flavor = "multi_thread")]
async fn paczka_zaczeta_ze_starymi_nazwami_dochodzi() {
    const KLASA: &str = "zdjęcia.{20D04FE0-3AEA-1069-A2D8-08002B30309D}";
    let wpisy = vec![
        wpis(0, KLASA, None),
        wpis(1, "duży.bin", Some(300)),
        wpis(0, "strona.url", Some(200)),
        wpis(0, "zwykły.bin", Some(100)),
        wpis(1, "pusty.lnk", Some(0)),
        wpis(0, "zwykły", None),
        wpis(6, "adres.url", Some(150)),
    ];
    // Ile rzeczy miało już właściwe nazwy, gdy program zgasł. `None`: jeszcze nie doszło do zmiany nazw.
    for zmienionych in [None, Some(0), Some(2), Some(4)] {
        let f = Folder::nowy("stare");
        let (b, co, cel) = odbiorca(&f, 64, &wpisy).await;
        let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 64, wpisy.clone());
        let (s, _) = z.zacznij().await;
        let mut d = z.dane().await;
        // Plik „adres.url” leży na końcu paczki i ma już część treści
        for i in 0..z.uklad.kawalkow() - u32::from(zmienionych.is_none()) {
            assert_eq!(Zly::poslij(&mut d, z.kawalek(i)).await, Some(crate::protokol::ZAPISANY));
        }
        drop((s, d));
        z.l.ucichnij().await;
        drop((z, b));
        // Od tego miejsca na dysku jest to, co zostawiłaby wersja 0.1.1
        let nowy = fs::read_dir(crate::odbior::folder_danych(&cel, &co.nr)).unwrap().next().unwrap().unwrap().path();
        let tmp = PathBuf::from(nowy.to_str().unwrap().trim_end_matches('_'));
        fs::rename(nowy, &tmp).unwrap();
        let przemianuj = |z: String, na: &str| if tmp.join(&z).exists() { fs::rename(tmp.join(z), tmp.join(na)).unwrap() };
        przemianuj(format!("{KLASA}_"), KLASA);
        przemianuj("strona.url_".into(), "strona.url");
        przemianuj(r"zwykły\adres.url_".into(), r"zwykły\adres.url");
        assert!(tmp.join(r"zwykły\adres.url").exists());
        let nazwy = [KLASA, "strona.url", "zwykły.bin", "zwykły"];
        if let Some(ile) = zmienionych {
            fs::write(tmp.join(KLASA).join("pusty.lnk"), "").unwrap();
            let mut dziennik: String = nazwy[..ile].iter().map(|n| format!("{{\"z\":\"{n}\",\"na\":\"{n}\"}}\n")).collect();
            nazwy[..ile].iter().for_each(|n| fs::rename(tmp.join(n), cel.join(n)).unwrap());
            if ile == nazwy.len() {
                dziennik += "{\"koniec\":true}\n";
            }
            fs::write(f.0.join("stan-b").join(format!("od-{}", co.nr)).join("koniec"), dziennik).unwrap();
        }
        // Co 0.1.1 zdążyła odłożyć do odebranych, tego już nie zmieniamy
        let stare: Vec<_> = drzewo(&cel).into_iter().map(|(n, _)| n).filter(|n| !n.starts_with(".przesmyk-")).collect();
        let mut b = Strona::nowa(&f, "stan-b", 64);
        b.p.przyjmij(b.ja, co.clone(), cel.clone()).await.unwrap();
        if zmienionych != Some(nazwy.len()) {
            assert_eq!(resztki(&cel), [""; 0], "{zmienionych:?}: dane, których nie użyjemy, zajmują miejsce potrzebne nowym");
            let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 64, wpisy.clone());
            let (s, _) = z.zacznij().await;
            let mut d = z.dane().await;
            assert_eq!(Zly::poslij(&mut d, z.kawalek(0)).await, Some(crate::protokol::ZAPISANY), "{zmienionych:?}");
            drop((s, d));
            z.l.ucichnij().await;
            drop((z, b));
            // Od nowa idzie tylko raz: następny start pamięta, co już doszło
            b = Strona::nowa(&f, "stan-b", 64);
            b.p.przyjmij(b.ja, co.clone(), cel.clone()).await.unwrap();
            let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 64, wpisy.clone());
            let (s, o) = z.zacznij().await;
            assert_eq!(o, OdOdbiorcy::Mapa(vec![1, 0]), "{zmienionych:?}");
            drop(s);
            z.l.ucichnij().await;
            let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 64, wpisy.clone());
            assert_eq!(z.wszystko().await, OdOdbiorcy::Cala);
        }
        let gdzie = b.odebrana().await;
        let grozna = |n: &&String| n.split('\\').any(|c| c.ends_with(".url") || c.ends_with(".lnk") || c.ends_with('}'));
        let grozne: Vec<_> = drzewo(&cel).into_iter().map(|(n, _)| n).filter(|n| !stare.contains(n)).collect();
        assert_eq!(grozne.iter().filter(grozna).collect::<Vec<_>>(), [""; 0], "{zmienionych:?}");
        assert_eq!(gdzie.len(), 4, "{zmienionych:?}: {gdzie:?}");
        let duzy = gdzie[0].join("duży.bin");
        for (p, t) in [(&duzy, vec![1; 300]), (&gdzie[1], vec![2; 200]), (&gdzie[2], vec![3; 100])] {
            assert_eq!(fs::read(p).unwrap(), t, "{zmienionych:?}: {p:?}");
        }
        assert_eq!(resztki(&cel), [""; 0], "{zmienionych:?}");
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
