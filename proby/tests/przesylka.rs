//! Pliki między dwoma całymi programami: spis, zgoda, zaszyfrowane połączenie, dysk i potwierdzenie. Bez Claude Code.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use proby::{Komputer, Swiat, api::Api};
use silnik::Czasy;
use wspolne::okno::{Polecenie, StanDrogi, StanOkna, TypSprawy};

async fn komputer(s: &Swiat, nazwa: &str) -> Komputer {
    s.komputer(nazwa, Api::nowe(|_| unreachable!()).await, Czasy::default()).await
}

async fn dwoje(s: &Swiat) -> (Komputer, Komputer) {
    let (a, b) = tokio::join!(komputer(s, "Ola"), komputer(s, "Bartek"));
    s.poznaj(&a, &b, None).await;
    (a, b)
}

/// Treść, której nie da się spakować, za każdym razem inna.
fn losowe(ile: usize) -> Vec<u8> {
    let mut x = u64::from_le_bytes(wspolne::Nr::losowy().0[..8].try_into().unwrap()) | 1;
    let mut b = Vec::with_capacity(ile + 8);
    while b.len() < ile {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        b.extend(x.to_le_bytes());
    }
    b.truncate(ile);
    b
}

/// Folder, do którego trafiają rzeczy od Oli.
fn od_oli(b: &Komputer) -> PathBuf {
    b.folder.join("pobrane").join("Ola")
}

async fn az_jest(co: &str, f: impl Fn() -> bool) {
    let t = Instant::now();
    while !f() {
        assert!(t.elapsed() < Duration::from_secs(60), "nie doczekałem się: {co}");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

async fn wyslij(a: &Komputer, pliki: Vec<PathBuf>) {
    let osoba = a.stan().ludzie[0].id;
    assert_eq!(a.c.silnik.wybrano_pliki(osoba, pliki).await.blad, None);
}

fn w_drodze(s: &StanOkna) -> usize {
    s.ludzie.iter().map(|c| c.kolejka.len()).sum()
}

fn te_same(a: &Path, b: &Path) -> bool {
    fs::read(a).unwrap_or_default() == fs::read(b).unwrap_or_default()
}

#[tokio::test(flavor = "multi_thread")]
async fn plik_i_folder_dochodza_do_drugiego_programu() {
    let s = Swiat::nowy().await;
    let (a, b) = dwoje(&s).await;
    let f = s.folder.join("moje");
    fs::create_dir_all(f.join("zdjęcia/z wakacji")).unwrap();
    fs::create_dir_all(f.join("zdjęcia/puste")).unwrap();
    fs::write(f.join("zdjęcia/z wakacji/morze.jpg"), losowe(700_000)).unwrap();
    fs::write(f.join("raport.pdf"), losowe(9_000_000)).unwrap();
    let odebrane = Polecenie::Odebrane { osoba: b.stan().ludzie[0].id };
    assert!(b.zrob(odebrane.clone()).await.info.is_some(), "nie ma jeszcze czego pokazać");
    let (t, przekaznik) = (Instant::now(), s.przez_przekaznik());
    wyslij(&a, vec![f.join("zdjęcia"), f.join("raport.pdf")]).await;
    let cel = od_oli(&b);
    az_jest("plik i folder", || cel.join("raport.pdf").exists() && cel.join("zdjęcia").exists()).await;
    println!("9,7 MB od kliknięcia do gotowego pliku: {:?}", t.elapsed());
    assert!(te_same(&f.join("raport.pdf"), &cel.join("raport.pdf")));
    assert!(te_same(&f.join("zdjęcia/z wakacji/morze.jpg"), &cel.join("zdjęcia/z wakacji/morze.jpg")));
    assert!(cel.join("zdjęcia/puste").is_dir());
    // Obie strony wiedzą, że to już koniec, i nic po sobie nie zostawiają.
    tokio::join!(a.az("nic nie wisi", |s| w_drodze(s) == 0), b.az("nic nie wisi", |s| w_drodze(s) == 0));
    assert_eq!(fs::read_dir(&cel).unwrap().count(), 2);
    assert_eq!(b.zrob(odebrane).await.info, None, "folder się otwiera");
    let przekaznik = s.przez_przekaznik() - przekaznik;
    println!("przez przekaźnik: {przekaznik} B, a wcześniej {} B", s.przez_przekaznik() - przekaznik);
    assert!(s.przez_przekaznik() > przekaznik, "licznik przekaźnika stoi, więc nic nie mówi");
    assert!(przekaznik < 1_000_000, "plik szedł przez przekaźnik: {przekaznik} B");
    let stan = a.folder.join("dane").join("pliki");
    az_jest("spis nadawcy znika", || fs::read_dir(&stan).unwrap().count() == 0).await;
    tokio::join!(a.c.zamknij(), b.c.zamknij());
}

#[tokio::test(flavor = "multi_thread")]
async fn odmowa_i_zgoda_czlowieka() {
    let s = Swiat::nowy().await;
    let (a, b) = dwoje(&s).await;
    let osoba = b.stan().ludzie[0].id;
    assert_eq!(b.zrob(Polecenie::Wpuszcza { osoba, tak: false }).await.blad, None);
    b.az("wpuszczanie wyłączone", |s| !s.ludzie[0].wpuszcza).await;
    let f = s.folder.join("moje");
    fs::create_dir_all(&f).unwrap();
    for (i, tak) in [(1, false), (2, true)] {
        let p = f.join(format!("{i}.bin"));
        fs::write(&p, losowe(100_000)).unwrap();
        wyslij(&a, vec![p.clone()]).await;
        a.az("czeka na zgodę", |s| s.ludzie[0].kolejka.iter().any(|w| w.stan == StanDrogi::CzekaNaZgode)).await;
        let x = b.sprawa(TypSprawy::Plik).await;
        assert!(x.tekst.contains(&format!("{i}.bin")), "{}", x.tekst);
        let p2 = if tak { Polecenie::Tak { sprawa: x.id } } else { Polecenie::Nie { sprawa: x.id } };
        assert_eq!(b.zrob(p2).await.blad, None);
        a.az("po decyzji nic nie wisi", |s| w_drodze(s) == 0).await;
        let gotowy = od_oli(&b).join(format!("{i}.bin"));
        if tak {
            az_jest("plik po zgodzie", || te_same(&p, &gotowy)).await;
        } else {
            assert!(!gotowy.exists());
        }
    }
    tokio::join!(a.c.zamknij(), b.c.zamknij());
}

/// Tyle postępu może przepaść razem z programem: cztery kawałki, które dopiero leciały i nie były jeszcze na dysku.
const W_LOCIE: u64 = 4 * (4 << 20);

/// Program drugiej osoby znika w połowie pliku i wraca. Plik idzie dalej od tego, co było już na dysku.
#[tokio::test(flavor = "multi_thread")]
async fn wylaczony_w_polowie_wraca_do_tego_samego_miejsca() {
    let s = Swiat::nowy().await;
    let (a, b) = dwoje(&s).await;
    let plik = s.folder.join("film.mkv");
    fs::write(&plik, losowe(160_000_000)).unwrap();
    let osoba = a.stan().ludzie[0].id;
    assert_eq!(a.zrob(Polecenie::LimitMbit { osoba, mbit: Some(300) }).await.blad, None);
    wyslij(&a, vec![plik.clone()]).await;
    let zrobione = |s: &StanOkna| s.ludzie.iter().flat_map(|c| &c.kolejka).map(|w| w.zrobione).max().unwrap_or(0);
    b.az("połowa pliku", |s| zrobione(s) > 60_000_000).await;
    b.c.zamknij().await;
    a.az("znajomy zniknął", |s| s.ludzie[0].droga.is_none()).await;
    let przed = zrobione(&a.stan());
    assert_eq!(a.zrob(Polecenie::LimitMbit { osoba, mbit: None }).await.blad, None);
    let b = komputer(&s, "Bartek").await;
    let t = Instant::now();
    let po = b.az("plik idzie dalej", |s| zrobione(s) > 0).await;
    assert!(zrobione(&po) + W_LOCIE >= 60_000_000, "zaczął od {} B, a przed zamknięciem było {przed} B", zrobione(&po));
    let gotowy = od_oli(&b).join("film.mkv");
    az_jest("plik po powrocie", || gotowy.exists()).await;
    println!("reszta po powrocie: {:?}", t.elapsed());
    assert!(te_same(&plik, &gotowy));
    a.az("nadawca też wie", |s| w_drodze(s) == 0).await;
    tokio::join!(a.c.zamknij(), b.c.zamknij());
}

#[tokio::test(flavor = "multi_thread")]
async fn obie_strony_wysylaja_naraz() {
    let s = Swiat::nowy().await;
    let (a, b) = dwoje(&s).await;
    let osoby = [(&a, "Bartek", &b), (&b, "Ola", &a)];
    for (kto, _, _) in osoby {
        for i in 0..5 {
            let p = kto.folder.join(format!("{i}.bin"));
            fs::write(&p, losowe(20_000_000 + i)).unwrap();
            wyslij(kto, vec![p]).await;
        }
    }
    let t = Instant::now();
    for (kto, _, do_kogo) in osoby {
        for i in 0..5 {
            let (skad, dokad) = (kto.folder.join(format!("{i}.bin")), do_kogo.folder.join("pobrane").join(&kto.nazwa).join(format!("{i}.bin")));
            az_jest("wszystkie paczki", || dokad.exists()).await;
            println!("{} {i}: {:?}", kto.nazwa, t.elapsed());
            assert!(te_same(&skad, &dokad), "{i}");
        }
    }
    println!("10 paczek po 20 MB w obie strony: {:?}", t.elapsed());
    tokio::join!(a.az("nic nie wisi", |s| w_drodze(s) == 0), b.az("nic nie wisi", |s| w_drodze(s) == 0));
    tokio::join!(a.c.zamknij(), b.c.zamknij());
}

/// Zajmuje na chwilę dwa razy tyle miejsca, ile ma plik. `PROBY_GB` zmienia rozmiar.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "10 GB na dysku i kilka minut"]
async fn duzy_plik_z_przerwaniami() {
    let giga: u64 = std::env::var("PROBY_GB").ok().and_then(|x| x.parse().ok()).unwrap_or(10);
    let s = Swiat::nowy().await;
    let (mut a, mut b) = dwoje(&s).await;
    let osoba = b.stan().ludzie[0].id;
    assert_eq!(b.zrob(Polecenie::Wpuszcza { osoba, tak: false }).await.blad, None);
    let plik = s.folder.join("film.mkv");
    {
        let (mut z, mut f) = (losowe(16_000_000), fs::File::create(&plik).unwrap());
        for i in 0..giga * 1000 / 16 {
            for strona in z.chunks_mut(4096) {
                strona[..8].copy_from_slice(&i.to_le_bytes()); // żadne dwa miejsca w pliku nie są takie same
            }
            std::io::Write::write_all(&mut f, &z).unwrap();
        }
    }
    let wszystko = fs::metadata(&plik).unwrap().len();
    let przekaznik = s.przez_przekaznik();
    wyslij(&a, vec![plik.clone()]).await;
    let x = b.sprawa(TypSprawy::Plik).await;
    assert_eq!(b.zrob(Polecenie::Tak { sprawa: x.id }).await.blad, None);
    let t = Instant::now();
    let zrobione = |s: &StanOkna| s.ludzie.iter().flat_map(|c| &c.kolejka).map(|w| w.zrobione).max().unwrap_or(0);
    for (i, czesc) in [15, 30, 45, 60, 75, 90].into_iter().enumerate() {
        let (cel, k) = (wszystko / 100 * czesc, &b);
        let start = Instant::now();
        while zrobione(&k.stan()) < cel {
            assert!(start.elapsed() < Duration::from_secs(300), "{:#?}", k.stan());
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        let przed = zrobione(&b.stan());
        if i % 2 == 0 {
            b.c.zamknij().await;
            b = komputer(&s, "Bartek").await;
        } else {
            a.c.zamknij().await;
            a = komputer(&s, "Ola").await;
        }
        let po = b.az("idzie dalej", |s| zrobione(s) > 0).await;
        println!("{czesc}%: {:?}, przed {} MB, po {} MB", t.elapsed(), przed / 1_000_000, zrobione(&po) / 1_000_000);
        assert!(zrobione(&po) + 200_000_000 > przed, "za dużo do wysłania od nowa");
    }
    let gotowy = od_oli(&b).join("film.mkv");
    let start = Instant::now();
    while !gotowy.exists() {
        assert!(start.elapsed() < Duration::from_secs(300), "{:#?}", b.stan());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    println!("{giga} GB, 6 przerwań: {:?}, przez przekaźnik {} B", t.elapsed(), s.przez_przekaznik() - przekaznik);
    let suma = |p: PathBuf| {
        tokio::task::spawn_blocking(move || {
            let (mut f, mut h, mut bufor) = (fs::File::open(p).unwrap(), blake3::Hasher::new(), vec![0; 4 << 20]);
            loop {
                match std::io::Read::read(&mut f, &mut bufor).unwrap() {
                    0 => return h.finalize(),
                    n => _ = h.update(&bufor[..n]),
                }
            }
        })
    };
    let (x, y) = tokio::join!(suma(plik), suma(gotowy));
    assert_eq!(x.unwrap(), y.unwrap());
    tokio::join!(a.c.zamknij(), b.c.zamknij());
}
