use super::*;
use wspolne::styki::BladSieci;

#[tokio::test(flavor = "multi_thread")]
async fn plik_folder_i_puste_foldery_wracaja_takie_same() {
    let f = Folder::nowy("podstawy");
    let folder = przyklad(&f, "zdjęcia");
    let plik = f.plik("raport.pdf", losowe(30_000));
    let pusty = f.plik("pusty.txt", "");
    let stara = std::time::SystemTime::now() - Duration::from_secs(400 * 86400);
    fs::File::options().write(true).open(&plik).unwrap().set_modified(stara).unwrap();
    let mut p = Para::nowa(&f, 4096, vec![folder.clone(), plik.clone(), pusty]).await;
    assert_eq!((p.spisane.nazwa.as_str(), p.spisane.plikow), ("zdjęcia i 2 inne", 16));
    let l = p.lacze();
    p.wyslij(&l).await.unwrap();
    let gdzie = p.b.odebrana().await;
    assert_eq!(gdzie, ["zdjęcia", "raport.pdf", "pusty.txt"].map(|n| p.cel.join(n)));
    assert_eq!(drzewo(&gdzie[0]), drzewo(&folder));
    assert_eq!(drzewo(&gdzie[1]), drzewo(&plik));
    let data = fs::metadata(&gdzie[1]).unwrap().modified().unwrap();
    assert!(data.duration_since(stara).unwrap_or_else(|e| e.duration()) < Duration::from_secs(1), "data pliku ginie");
    assert_eq!(resztki(&p.cel), [""; 0]);
    // Ponowne wysłanie po utracie potwierdzenia: odbiorca już ma i nie robi drugiego egzemplarza.
    p.wyslij(&p.lacze()).await.unwrap();
    assert_eq!(fs::read_dir(&p.cel).unwrap().count(), 3);
    // Po restarcie odbiorcy tak samo, a silnik dostaje te same ścieżki.
    p.odbiorca_wstaje(&f, ustawienia(4096)).await.unwrap();
    assert_eq!(p.b.odebrana().await, gdzie);
    p.wyslij(&p.lacze()).await.unwrap();
    // Zapomnienie paczki zostawia gotowe pliki.
    p.b.p.porzuc(p.nr).await;
    assert!(gdzie.iter().all(|g| g.exists()));
    assert_eq!(p.wyslij(&p.lacze()).await, Err(BladPlikow::Nieznana));
}

#[tokio::test(flavor = "multi_thread")]
async fn sam_pusty_folder_tez_dochodzi() {
    let f = Folder::nowy("pusty");
    let folder = f.0.join("nic tu nie ma");
    fs::create_dir_all(&folder).unwrap();
    let mut p = Para::nowa(&f, 1024, vec![folder]).await;
    assert_eq!((p.spisane.plikow, p.spisane.bajty), (0, 0));
    p.wyslij(&p.lacze()).await.unwrap();
    assert!(p.b.odebrana().await[0].is_dir());
}

#[tokio::test(flavor = "multi_thread")]
async fn postep_po_obu_stronach() {
    let f = Folder::nowy("postep");
    let plik = f.plik("film.mkv", losowe(3_000_000));
    let mut p = Para::nowa(&f, 16 << 10, vec![plik]).await;
    p.wyslij(&p.lacze()).await.unwrap();
    for z in [p.a.zdarzenia(), p.b.zdarzenia()] {
        let postepy: Vec<u64> = z.iter().filter_map(|z| match z {
            ZdarzeniePlikow::Postep { zrobione, bajty: 3_000_000, .. } => Some(*zrobione),
            _ => None,
        }).collect();
        assert!(postepy.is_sorted() && postepy.len() >= 2 && *postepy.last().unwrap() <= 3_000_000, "{postepy:?}");
        assert!(z.iter().any(|z| matches!(z, ZdarzeniePlikow::Sprawdzam { .. })));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn trzy_paczki_naraz_dziela_sie_strumieniami() {
    let f = Folder::nowy("trzy");
    let mut p = Para::nowa(&f, 4096, vec![f.plik("0.bin", losowe(200_000))]).await;
    let l = p.lacze();
    let mut nr = vec![p.nr];
    for i in 1..3 {
        let n = Nr::losowy();
        let s = p.a.p.spisz(n, vec![f.plik(&format!("{i}.bin"), losowe(200_000))]).await.unwrap();
        p.b.p.przyjmij(p.a.ja, zapowiedz(n, &s), p.cel.clone()).await.unwrap();
        nr.push(n);
    }
    let zadania: Vec<_> = nr.into_iter().map(|n| {
        let (a, l) = (p.a.p.clone(), l.clone());
        tokio::spawn(async move { a.wyslij(n, l).await })
    }).collect();
    for z in zadania {
        z.await.unwrap().unwrap();
    }
    for i in 0..3 {
        p.b.odebrana().await;
        assert_eq!(fs::read(p.cel.join(format!("{i}.bin"))).unwrap(), fs::read(f.0.join(format!("{i}.bin"))).unwrap());
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn istniejacy_plik_dostaje_2() {
    let f = Folder::nowy("drugi");
    let plik = f.plik("Raport.pdf", "nowy");
    let folder = przyklad(&f, "zdjęcia");
    let mut p = Para::nowa(&f, 1024, vec![plik, folder.clone()]).await;
    fs::create_dir_all(&p.cel).unwrap();
    fs::write(p.cel.join("raport.PDF"), "stary").unwrap();
    fs::write(p.cel.join("raport (2).pdf"), "też stary").unwrap();
    fs::create_dir(p.cel.join("ZDJĘCIA")).unwrap();
    p.wyslij(&p.lacze()).await.unwrap();
    assert_eq!(p.b.odebrana().await, ["Raport (3).pdf", "zdjęcia (2)"].map(|n| p.cel.join(n)));
    assert_eq!(fs::read_to_string(p.cel.join("raport.PDF")).unwrap(), "stary");
    assert_eq!(fs::read_to_string(p.cel.join("Raport (3).pdf")).unwrap(), "nowy");
    assert_eq!(drzewo(&p.cel.join("zdjęcia (2)")), drzewo(&folder));
}

#[tokio::test(flavor = "multi_thread")]
async fn oznaczenie_z_internetu() {
    let f = Folder::nowy("internet");
    let folder = przyklad(&f, "paczka");
    let mut p = Para::nowa(&f, 1024, vec![folder, f.plik("program.exe", losowe(5000))]).await;
    p.wyslij(&p.lacze()).await.unwrap();
    let gdzie = p.b.odebrana().await;
    let znak = |p: PathBuf| fs::read_to_string(format!("{}:Zone.Identifier", p.display())).unwrap_or_default();
    assert_eq!(znak(gdzie[1].clone()), "[ZoneTransfer]\r\nZoneId=3\r\n");
    let pliki = drzewo(&gdzie[0]).into_iter().filter(|(_, t)| t.is_some());
    for (n, _) in pliki {
        assert_eq!(znak(gdzie[0].join(&n)), "[ZoneTransfer]\r\nZoneId=3\r\n", "{n}");
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn dowiazania_pominiete() {
    let f = Folder::nowy("dowiazania");
    f.plik("poza/tajne.txt", "nie wysyłaj");
    f.plik("paczka/zwykły.txt", "wysyłaj");
    let polacz = |z: &str, na: &str| {
        let w = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(f.0.join(z)).arg(f.0.join(na)).output().unwrap();
        assert!(w.status.success(), "{}", String::from_utf8_lossy(&w.stderr));
    };
    polacz(r"paczka\dowiązanie", "poza");
    polacz(r"paczka\w kółko", "paczka");
    let mut p = Para::nowa(&f, 1024, vec![f.0.join("paczka")]).await;
    assert_eq!(p.spisane.plikow, 1);
    p.wyslij(&p.lacze()).await.unwrap();
    let gdzie = p.b.odebrana().await;
    assert_eq!(drzewo(&gdzie[0]), [("zwykły.txt".to_owned(), Some(b"wysy\xc5\x82aj".to_vec()))]);
}

#[tokio::test(flavor = "multi_thread")]
async fn plik_tylko_w_chmurze_zglasza_blad() {
    let f = Folder::nowy("chmura");
    let plik = f.plik("folder/umowa.docx", "treść");
    let atrybut = |a: &str| assert!(std::process::Command::new("attrib").arg(a).arg(&plik).status().unwrap().success());
    atrybut("+O");
    let a = Strona::nowa(&f, "stan-a", 1024);
    for zrodlo in [plik.clone(), f.0.join("folder")] {
        assert_eq!(a.p.spisz(Nr::losowy(), vec![zrodlo]).await, Err(BladPlikow::Chmura("umowa.docx".into())));
    }
    // Plik był na dysku przy spisie, a potem chmura go zabrała. Też nie wolno go po cichu ściągać.
    atrybut("-O");
    let p = Para::nowa(&f, 1024, vec![plik.clone()]).await;
    atrybut("+O");
    assert_eq!(p.wyslij(&p.lacze()).await, Err(BladPlikow::Chmura("umowa.docx".into())));
    atrybut("-O");
}

#[tokio::test(flavor = "multi_thread")]
async fn bledne_zrodla_maja_jasne_zdania() {
    let f = Folder::nowy("zrodla");
    let a = Strona::nowa(&f, "stan-a", 1024);
    let e = a.p.spisz(Nr::losowy(), vec![f.0.join("nie ma mnie.txt")]).await.unwrap_err();
    assert_eq!(e.to_string(), "nie mogę odczytać „nie ma mnie.txt”");
    // Spis przepadł, na przykład ktoś wyczyścił folder programu.
    let l = Lacze::nowe(a.dyn_(), a.ja);
    assert!(matches!(a.p.wyslij(Nr::losowy(), l).await, Err(BladPlikow::Dysk(_))));
}

/// Pełna wielkość kawałków i prawdziwe ustawienia, żeby zobaczyć prędkość.
#[tokio::test(flavor = "multi_thread")]
async fn duzy_plik_z_prawdziwymi_ustawieniami() {
    let f = Folder::nowy("duzy");
    let tresc = losowe(150 << 20);
    let plik = f.plik("duży.bin", &tresc);
    let mut p = Para::z(&f, Ustawienia::default(), Ustawienia::default(), vec![plik]).await;
    let t = std::time::Instant::now();
    p.wyslij(&p.lacze()).await.unwrap();
    println!("150 MiB: {:?}", t.elapsed());
    assert!(fs::read(&p.b.odebrana().await[0]).unwrap() == tresc);
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "trwa minuty i zapisuje sto tysięcy plików"]
async fn sto_tysiecy_malych_plikow() {
    let f = Folder::nowy("sto-tysiecy");
    let r = losowe(3000);
    for i in 0..100_000 {
        f.plik(&format!("dużo/{}/{i}.dat", i % 100), &r[..1000 + i % 2000]);
    }
    let t = std::time::Instant::now();
    let mut p = Para::z(&f, Ustawienia::default(), Ustawienia::default(), vec![f.0.join("dużo")]).await;
    println!("spis: {:?}", t.elapsed());
    p.wyslij(&p.lacze()).await.unwrap();
    println!("całość: {:?}", t.elapsed());
    let gdzie = p.b.odebrana().await;
    assert_eq!(drzewo(&gdzie[0]), drzewo(&f.0.join("dużo")));
}

#[tokio::test(flavor = "multi_thread")]
async fn bez_drogi_wprost_silnik_dostaje_droge() {
    let f = Folder::nowy("bez-drogi");
    let p = Para::nowa(&f, 1024, vec![f.plik("a.txt", "a")]).await;
    let l = Lacze::zrywane(p.b.dyn_(), p.a.ja, 0);
    assert_eq!(p.wyslij(&l).await, Err(BladPlikow::Droga(BladSieci::BrakDrogiWprost)));
}
