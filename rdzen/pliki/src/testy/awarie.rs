use super::*;
use crate::miejsce::{ZOSTAW, na_dysku};
use std::sync::atomic::AtomicI64;
use tokio::task::JoinSet;
use wspolne::styki::BladSieci;

const DROGA: Result<(), BladPlikow> = Err(BladPlikow::Droga(BladSieci::BrakDrogiWprost));

#[cfg(windows)]
#[tokio::test(flavor = "multi_thread")]
async fn chwilowo_zajete_zrodlo_nie_przerywa_wysylki() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Folder::nowy("zajete-zrodlo");
    let plik = f.plik("raport.pdf", losowe(3000));
    let p = Para::nowa(&f, 1024, vec![plik.clone()]).await;
    let blokada = fs::File::options().read(true).share_mode(0).open(plik).unwrap();
    let zwolnij = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(2)).await;
        drop(blokada);
    });
    let wynik = p.wyslij(&p.lacze()).await;
    zwolnij.await.unwrap();
    assert!(wynik.is_ok(), "zajęte źródło przerwało wysyłkę: {wynik:?}");
}

/// Zerwanie po każdej możliwej liczbie bajtów, także w trakcie domykania, a co drugi raz także restart odbiorcy.
#[tokio::test(flavor = "multi_thread")]
async fn przerwanie_w_kazdym_miejscu_wznawia() {
    let f = Folder::nowy("przerwanie");
    let folder = przyklad(&f, "zdjęcia");
    let plik = f.plik("raport.pdf", losowe(3000));
    let zrodla = vec![folder.clone(), plik];
    let wzorzec = Para::nowa(&f, 1024, zrodla.clone()).await;
    let l = wzorzec.lacze();
    wzorzec.wyslij(&l).await.unwrap();
    let razem = l.poszlo();
    let ma_byc = (drzewo(&folder), fs::read(f.0.join("raport.pdf")).unwrap());

    let mut zadania = JoinSet::new();
    let (mut zerwane, mut ile) = (0, 0);
    for po in (0..razem + 200).step_by(83) {
        ile += 1;
        while zadania.len() >= 8 {
            zerwane += zadania.join_next().await.unwrap().unwrap();
        }
        let (zrodla, ma_byc) = (zrodla.clone(), ma_byc.clone());
        zadania.spawn(async move {
            let f = Folder::nowy("przerwanie-1");
            let mut p = Para::nowa(&f, 1024, zrodla).await;
            let pierwsza = p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, po)).await;
            assert!(pierwsza == DROGA || pierwsza == Ok(()), "po {po} B: {pierwsza:?}");
            if po % 2 == 0 {
                p.odbiorca_wstaje(&f, ustawienia(1024)).await.unwrap();
            }
            p.wyslij(&p.lacze()).await.unwrap_or_else(|e| panic!("po {po} B drugi raz: {e:?}"));
            let gdzie = p.b.odebrana().await;
            assert_eq!(gdzie, ["zdjęcia", "raport.pdf"].map(|n| p.cel.join(n)), "po {po} B");
            assert_eq!((drzewo(&gdzie[0]), fs::read(&gdzie[1]).unwrap()), ma_byc, "po {po} B");
            assert_eq!(fs::read_dir(&p.cel).unwrap().count(), 2, "po {po} B");
            pierwsza.is_err() as usize
        });
    }
    zerwane += zadania.join_all().await.into_iter().sum::<usize>();
    println!("zerwań {zerwane} z {ile}, cała droga {razem} B");
    assert!(zerwane > ile / 2);
}

#[tokio::test(flavor = "multi_thread")]
async fn wznowienie_powtarza_tylko_kilka_kawalkow() {
    let f = Folder::nowy("wznowienie");
    let plik = f.plik("film.mkv", losowe(4_000_000));
    let mut p = Para::nowa(&f, 16 << 10, vec![plik.clone()]).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 3_000_000)).await, DROGA);
    // Pada także nadawca, więc spis musi wrócić z dysku.
    p.a = Strona::nowa(&f, "stan-a", 16 << 10);
    p.a.p.posprzataj(vec![p.nr]).await;
    p.odbiorca_wstaje(&f, ustawienia(16 << 10)).await.unwrap();
    let l = p.lacze();
    p.wyslij(&l).await.unwrap();
    assert!(l.poszlo() < 1_200_000, "poszło drugi raz {} B", l.poszlo());
    assert!(fs::read(&p.b.odebrana().await[0]).unwrap() == fs::read(plik).unwrap());
}

fn przywroc_date(p: &Path, zmien: impl FnOnce()) {
    let data = fs::metadata(p).unwrap().modified().unwrap();
    zmien();
    fs::File::options().write(true).open(p).unwrap().set_modified(data).unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn zmienione_zrodlo_zaczyna_od_nowa() {
    let f = Folder::nowy("zmienione");
    let a = f.plik("paczka/a.bin", losowe(100_000));
    let znika = f.plik("paczka/znika.bin", losowe(50_000));
    f.plik("paczka/z.bin", losowe(100_000));
    let mut p = Para::nowa(&f, 4096, vec![f.0.join("paczka")]).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 200_000)).await, DROGA);
    p.a.zdarzenia();
    // Ten sam rozmiar i ta sama data, inna treść. Drugi plik znika.
    let nowa = losowe(100_000);
    przywroc_date(&a, || fs::write(&a, &nowa).unwrap());
    fs::remove_file(znika).unwrap();
    let l = p.lacze();
    p.wyslij(&l).await.unwrap();
    let zdania: Vec<_> = p.a.zdarzenia().into_iter().filter_map(|z| match z {
        ZdarzeniePlikow::OdNowa { powod, .. } => Some(powod),
        _ => None,
    }).collect();
    assert_eq!(zdania.len(), 1);
    assert!(zdania[0].contains("zmienił się w trakcie wysyłania"), "{}", zdania[0]);
    let gdzie = p.b.odebrana().await;
    assert_eq!(drzewo(&gdzie[0]), drzewo(&f.0.join("paczka")));
    assert_eq!(fs::read(gdzie[0].join("a.bin")).unwrap(), nowa);
    assert!(!gdzie[0].join("znika.bin").exists(), "plik skasowany u nadawcy nie może dojść ze starej wersji");
}

#[tokio::test(flavor = "multi_thread")]
async fn wieksza_paczka_bez_nowej_zgody_nie_idzie() {
    let f = Folder::nowy("urosla");
    let plik = f.plik("lista.txt", "stara");
    let p = Para::nowa(&f, 1024, vec![plik.clone()]).await;
    fs::write(&plik, "o wiele dłuższa").unwrap();
    assert_eq!(p.wyslij(&p.lacze()).await, Err(BladPlikow::Wieksza));
    // Mniejsza mieści się w zgodzie.
    fs::write(&plik, "x").unwrap();
    p.wyslij(&p.lacze()).await.unwrap();
    assert_eq!(fs::read_to_string(p.cel.join("lista.txt")).unwrap(), "x");
}

#[tokio::test(flavor = "multi_thread")]
async fn ciagle_zmieniany_plik_poddaje_sie_z_nazwa() {
    let f = Folder::nowy("ciagle");
    let plik = f.plik("dziennik.log", vec![b'a'; 200_000]);
    let p = Para::nowa(&f, 1024, vec![plik.clone()]).await;
    let stop = tokio_util::sync::CancellationToken::new();
    let (s, q) = (stop.clone(), plik.clone());
    let pisarz = std::thread::spawn(move || {
        use std::os::windows::fs::FileExt;
        let f = fs::File::options().write(true).open(q).unwrap();
        while !s.is_cancelled() {
            f.seek_write(b"b", 0).unwrap();
        }
    });
    let w = p.wyslij(&p.lacze()).await;
    stop.cancel();
    pisarz.join().unwrap();
    assert_eq!(w, Err(BladPlikow::Zmienia("dziennik.log".into())));
}

#[tokio::test(flavor = "multi_thread")]
async fn uszkodzony_na_dysku_kawalek_wraca_jeszcze_raz() {
    let f = Folder::nowy("uszkodzony");
    let plik = f.plik("film.mkv", losowe(400_000));
    let mut p = Para::nowa(&f, 4096, vec![plik.clone()]).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 300_000)).await, DROGA);
    // Coś przekręciło dane, które już były na dysku i w mapie.
    let dane = walk(&p.cel).into_iter().find(|p| p.ends_with("film.mkv")).unwrap();
    let mut b = fs::read(&dane).unwrap();
    b[10] ^= 255;
    fs::write(&dane, b).unwrap();
    p.wyslij(&p.lacze()).await.unwrap();
    assert!(fs::read(&p.b.odebrana().await[0]).unwrap() == fs::read(&plik).unwrap());
}

fn walk(p: &Path) -> Vec<PathBuf> {
    drzewo(p).into_iter().filter(|(_, t)| t.is_some()).map(|(n, _)| p.join(n)).collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn skasowany_folder_roboczy_zaczyna_od_zera() {
    let f = Folder::nowy("skasowany");
    let plik = f.plik("film.mkv", losowe(400_000));
    let mut p = Para::nowa(&f, 4096, vec![plik.clone()]).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 300_000)).await, DROGA);
    fs::remove_dir_all(p.cel.join(&resztki(&p.cel)[0])).unwrap();
    p.odbiorca_wstaje(&f, ustawienia(4096)).await.unwrap();
    p.wyslij(&p.lacze()).await.unwrap();
    assert!(fs::read(&p.b.odebrana().await[0]).unwrap() == fs::read(&plik).unwrap());
}

#[tokio::test(flavor = "multi_thread")]
async fn porzucenie_w_trakcie_kasuje_tylko_niedokonczone() {
    let f = Folder::nowy("porzucenie");
    let mut p = Para::nowa(&f, 4096, vec![f.plik("1.bin", losowe(5_000_000))]).await;
    fs::create_dir_all(&p.cel).unwrap();
    fs::write(p.cel.join("moje.txt"), "nie ruszaj").unwrap();
    let (a, l, nr) = (p.a.p.clone(), p.lacze(), p.nr);
    let wysylka = tokio::spawn(async move { a.wyslij(nr, l).await });
    p.b.czekaj_na("postęp", |z| matches!(z, ZdarzeniePlikow::Postep { zrobione, .. } if *zrobione > 0)).await;
    p.b.p.porzuc(nr).await;
    assert_eq!(wysylka.await.unwrap(), DROGA);
    assert_eq!(drzewo(&p.cel), [("moje.txt".to_owned(), Some(b"nie ruszaj".to_vec()))]);
    assert_eq!(fs::read_dir(f.0.join("stan-b")).unwrap().count(), 0);
    assert_eq!(p.wyslij(&p.lacze()).await, Err(BladPlikow::Nieznana));
    // Człowiek jednak się zgodził.
    p.b.p.przyjmij(p.a.ja, zapowiedz(nr, &p.spisane), p.cel.clone()).await.unwrap();
    p.wyslij(&p.lacze()).await.unwrap();
    p.a.p.porzuc(nr).await;
    assert_eq!(fs::read_dir(f.0.join("stan-a")).unwrap().count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn odlaczony_dysk_nie_zostawia_resztek_na_zawsze() {
    let f = Folder::nowy("odlaczony");
    let p = Para::nowa(&f, 4096, vec![f.plik("1.bin", losowe(500_000))]).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 200_000)).await, DROGA);
    let schowany = p.cel.with_file_name("odłączony");
    for _ in 0..100 {
        if fs::rename(&p.cel, &schowany).is_ok() {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    p.b.p.porzuc(p.nr).await;
    fs::rename(&schowany, &p.cel).unwrap();
    assert_eq!(resztki(&p.cel).len(), 1);
    p.b.p.posprzataj(vec![]).await;
    assert_eq!((resztki(&p.cel).len(), fs::read_dir(f.0.join("stan-b")).unwrap().count()), (0, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn sprzatanie_po_starcie_zostawia_otwarte() {
    let f = Folder::nowy("sprzatanie");
    let p = Para::nowa(&f, 4096, vec![f.plik("1.bin", losowe(500_000))]).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 200_000)).await, DROGA);
    let b = Strona::nowa(&f, "stan-b", 4096);
    b.p.posprzataj(vec![p.nr]).await;
    assert_eq!((resztki(&p.cel).len(), fs::read_dir(f.0.join("stan-b")).unwrap().count()), (1, 1));
    b.p.posprzataj(vec![]).await;
    assert_eq!((resztki(&p.cel).len(), fs::read_dir(f.0.join("stan-b")).unwrap().count()), (0, 0));
}

#[tokio::test(flavor = "multi_thread")]
async fn dwie_przesylki_nie_zjedza_tego_samego_miejsca() {
    let f = Folder::nowy("miejsce");
    let (a, b) = (Strona::nowa(&f, "stan-a", 4096), Strona::nowa(&f, "stan-b", 4096));
    let cel = f.0.join("pobrane");
    let mut paczki = vec![];
    for i in 0..2 {
        let nr = Nr::losowy();
        let s = a.p.spisz(nr, vec![f.plik(&format!("{i}.bin"), losowe(3_000_000))]).await.unwrap();
        paczki.push(zapowiedz(nr, &s));
    }
    // Miejsca starcza na jedną, choć każda osobno by się zmieściła.
    b.wolne.store(ZOSTAW + 5_000_000, Relaxed);
    b.p.przyjmij(a.ja, paczki[0].clone(), cel.clone()).await.unwrap();
    assert_eq!(b.p.przyjmij(a.ja, paczki[1].clone(), cel.clone()).await, Err(BladPlikow::BrakMiejsca));
    a.p.wyslij(paczki[0].nr, Lacze::nowe(b.dyn_(), a.ja)).await.unwrap();
    // Pierwsza jest już na dysku, więc jej rezerwacja wróciła do puli.
    b.p.przyjmij(a.ja, paczki[1].clone(), cel).await.unwrap();
    a.p.wyslij(paczki[1].nr, Lacze::nowe(b.dyn_(), a.ja)).await.unwrap();
}

/// Bez udawania: ile zostało, mówi Windows. Zapas 200 MB z każdej strony, bo inne programy też piszą.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "na chwilę zajmuje 1,2 GB na dysku"]
async fn prawdziwy_dysk_zostaje_z_zapasem() {
    const MB: u64 = 1_000_000;
    let f = Folder::nowy("prawdziwy-dysk");
    let duzy = f.plik("nagranie.bin", losowe(400 * MB as usize));
    let a = Strona::nowa(&f, "stan-a", 4 << 20);
    let zostaw = crate::windows::wolne(&f.0).unwrap() - 600 * MB;
    let m = Miejsce::nowe(zostaw, Arc::new(crate::windows::wolne));
    let (b, _zdarzenia) = uruchom_z(f.0.join("stan-b"), m, ustawienia(4 << 20)).unwrap();
    let (b, cel) = (Arc::new(b), f.0.join("pobrane"));
    let mut paczki = vec![];
    for _ in 0..2 {
        let nr = Nr::losowy();
        paczki.push(zapowiedz(nr, &a.p.spisz(nr, vec![duzy.clone()]).await.unwrap()));
    }
    b.przyjmij(a.ja, paczki[0].clone(), cel.clone()).await.unwrap();
    assert_eq!(b.przyjmij(a.ja, paczki[1].clone(), cel.clone()).await, Err(BladPlikow::BrakMiejsca), "obiecane pierwszej");
    a.p.wyslij(paczki[0].nr, Lacze::nowe(b.clone(), a.ja)).await.unwrap();
    assert_eq!(b.przyjmij(a.ja, paczki[1].clone(), cel.clone()).await, Err(BladPlikow::BrakMiejsca), "zajęte przez pierwszą");
    fs::remove_file(cel.join("nagranie.bin")).unwrap();
    b.przyjmij(a.ja, paczki[1].clone(), cel.clone()).await.unwrap();
    a.p.wyslij(paczki[1].nr, Lacze::nowe(b, a.ja)).await.unwrap();
    assert_eq!(fs::metadata(cel.join("nagranie.bin")).unwrap().len(), 400 * MB);
}

#[tokio::test(flavor = "multi_thread")]
async fn wznowienie_na_ciasnym_dysku_liczy_tylko_brakujace() {
    let f = Folder::nowy("ciasny");
    let zrodla: Vec<_> = (0..10).map(|i| f.plik(&format!("{i}.bin"), losowe(100_000))).collect();
    let mut p = Para::nowa(&f, 50_000, zrodla).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 600_000)).await, DROGA);
    let juz = walk(&p.cel).len() as u64;
    assert!((3..10).contains(&juz), "{juz}");
    // Zostało dokładnie tyle, ile trzeba na pliki, których jeszcze nie ma na dysku.
    let dokladnie = ZOSTAW + (10 - juz) * na_dysku(100_000);
    p.b = Strona::nowa(&f, "stan-b", 50_000);
    p.b.wolne.store(dokladnie - 1, Relaxed);
    let znowu = p.b.p.przyjmij(p.a.ja, zapowiedz(p.nr, &p.spisane), p.cel.clone()).await;
    assert_eq!(znowu, Err(BladPlikow::BrakMiejsca));
    p.b.wolne.store(dokladnie, Relaxed);
    p.b.p.przyjmij(p.a.ja, zapowiedz(p.nr, &p.spisane), p.cel.clone()).await.unwrap();
    p.wyslij(&p.lacze()).await.unwrap();
    assert_eq!(p.b.odebrana().await.len(), 10);
}

#[tokio::test(flavor = "multi_thread")]
async fn pelny_dysk_nie_psuje_gotowych() {
    let f = Folder::nowy("pelny");
    let mut p = Para::nowa(&f, 4096, vec![f.plik("pierwszy.bin", losowe(300_000))]).await;
    p.wyslij(&p.lacze()).await.unwrap();
    let gotowe = drzewo(&p.cel);
    p.b.zdarzenia();
    let nr = Nr::losowy();
    let s = p.a.p.spisz(nr, vec![f.plik("drugi.bin", losowe(300_000))]).await.unwrap();
    // Miejsca nie ma już przy zgodzie.
    p.b.wolne.store(ZOSTAW + 100_000, Relaxed);
    assert_eq!(p.b.p.przyjmij(p.a.ja, zapowiedz(nr, &s), p.cel.clone()).await, Err(BladPlikow::BrakMiejsca));
    // Inny program zapełnił dysk w połowie pliku.
    let u = Ustawienia { zapisow_do_konca: Some(AtomicI64::new(20)), ..ustawienia(4096) };
    p.b = Strona::z(&f, "stan-b", u);
    p.b.p.przyjmij(p.a.ja, zapowiedz(nr, &s), p.cel.clone()).await.unwrap();
    assert_eq!(p.a.p.wyslij(nr, p.lacze()).await, DROGA);
    let z = p.b.czekaj_na("przerwana", |z| matches!(z, ZdarzeniePlikow::Przerwana { .. })).await;
    assert_eq!(z, ZdarzeniePlikow::Przerwana { nr, blad: BladPlikow::BrakMiejsca });
    assert_eq!(p.b.zdarzenia().iter().filter(|z| matches!(z, ZdarzeniePlikow::Przerwana { .. })).count(), 0, "tylko raz");
    // Do decyzji człowieka niczego nie przyjmujemy, a potem sprzątamy po sobie.
    assert_eq!(p.a.p.wyslij(nr, p.lacze()).await, Err(BladPlikow::Nieznana));
    p.b.p.porzuc(nr).await;
    assert_eq!(drzewo(&p.cel), gotowe);
}

/// Inny program trzyma plik tylko przez chwilę. Paczka ma poczekać, a nie zniknąć.
#[tokio::test(flavor = "multi_thread")]
async fn zajety_plik_nie_przerywa_paczki() {
    use std::os::windows::fs::OpenOptionsExt;
    let f = Folder::nowy("zajety");
    let mut p = Para::nowa(&f, 4096, vec![f.plik("film.mkv", losowe(400_000))]).await;
    assert_eq!(p.wyslij(&Lacze::zrywane(p.b.dyn_(), p.a.ja, 200_000)).await, DROGA);
    let dane = walk(&p.cel).into_iter().find(|p| p.ends_with("film.mkv")).unwrap();
    let blokada = fs::File::options().read(true).share_mode(0).open(dane).unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1500));
        drop(blokada);
    });
    p.wyslij(&p.lacze()).await.unwrap();
    assert_eq!(p.b.odebrana().await.len(), 1);
}
