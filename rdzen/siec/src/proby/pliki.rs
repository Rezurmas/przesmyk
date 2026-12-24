use std::{
    io,
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use bytes::Bytes;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wspolne::styki::{BladSieci, Predkosc, Strumien};

use super::{
    lacze::{Lacze, Opis, Przekaznik},
    strona::*,
};
use crate::czasy::Czasy;

const S: fn(u64) -> Duration = Duration::from_secs;
const MS: fn(u64) -> Duration = Duration::from_millis;

async fn para(opis: Opis) -> (Strona, Strona, Lacze, Przekaznik) {
    let p = Przekaznik::nowy(MS(5)).await;
    let (ta, tb) = dwoje();
    let l = Lacze::nowe(opis);
    let urle = [p.url.clone()];
    let a = strona(&ta, l.a.clone(), &urle, Czasy::default()).await;
    let b = strona(&tb, l.b.clone(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(20), "oba tory", || a.wprost(b.ja) && b.wprost(a.ja) && a.ma_zapas(b.ja) && b.ma_zapas(a.ja)).await;
    az(S(10), "jedno połączenie", || a.osoba(b.ja).expect("osoba").lacza(crate::osoba::Tor::Dom).1.len() == 1).await;
    (a, b, l, p)
}

async fn otworz(a: &Strona, b: &mut Strona) -> (Strumien, Strumien) {
    let mut nasz = a.siec.plik(b.ja).await.expect("strumień pliku");
    nasz.pisz.write_all(b"!").await.expect("pierwszy bajt");
    let (od, mut ich) = tokio::time::timeout(S(5), b.pliki.recv()).await.expect("strumień doszedł").expect("strumień");
    assert_eq!(od, a.ja);
    assert_eq!(ich.czytaj.read_u8().await.expect("bajt"), b'!');
    (nasz, ich)
}

/// Pisze bez końca i oddaje błąd, który to przerwał. Obok liczy, ile bajtów przyjęła sieć.
fn lej(mut s: Strumien, ile: Arc<AtomicU64>) -> tokio::task::JoinHandle<(io::Error, Strumien)> {
    tokio::spawn(async move {
        let porcja = vec![7u8; 256 << 10];
        loop {
            match s.pisz.write(&porcja).await {
                Ok(n) => ile.fetch_add(n as u64, Relaxed),
                Err(e) => return (e, s),
            };
        }
    })
}

fn wylewaj(mut s: Strumien, ile: Arc<AtomicU64>) -> tokio::task::JoinHandle<io::Result<()>> {
    tokio::spawn(async move {
        let mut buf = vec![0u8; 256 << 10];
        loop {
            match s.czytaj.read(&mut buf).await? {
                0 => return Ok(()),
                n => ile.fetch_add(n as u64, Relaxed),
            };
        }
    })
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn plik_bez_drogi_wprost_odmawia() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let (ga, gb) = bez_drogi_wprost();
    let urle = [p.url.clone()];
    let a = strona(&ta, ga, &urle, Czasy::default()).await;
    let b = strona(&tb, gb, &urle, Czasy::default()).await;
    assert_eq!(a.siec.plik(b.ja).await.err(), Some(BladSieci::PozaZasiegiem));
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(20), "połączenie przez przekaźnik", || a.osoba(b.ja).and_then(|o| o.trasy().glowna).is_some()).await;
    assert_eq!(a.siec.plik(b.ja).await.err(), Some(BladSieci::BrakDrogiWprost));
    assert!(a.list(b.ja, "a list przechodzi").await);
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn plik_zrywa_sie_ze_znikajaca_droga() {
    let (a, mut b, l, p) = para(Opis { mbit: 80.0, ..Opis::default() }).await;
    let (nasz, ich) = otworz(&a, &mut b).await;
    let (wyslane, odebrane) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicU64::new(0)));
    let (pisarz, czytelnik) = (lej(nasz, wyslane.clone()), wylewaj(ich, odebrane.clone()));
    az(S(10), "plik ruszył", || odebrane.load(Relaxed) > 4 << 20).await;
    let przed = p.ile();
    l.tnij(true);
    let t = Instant::now();
    let (blad, mut nasz) = tokio::time::timeout(S(9), pisarz).await.expect("nadawca widzi zerwanie").expect("zadanie");
    let po_ilu = t.elapsed();
    let ich_blad = tokio::time::timeout(S(9), czytelnik).await.expect("odbiorca widzi zerwanie").expect("zadanie");
    assert!(ich_blad.is_err(), "urwany plik nie może wyglądać na skończony");
    assert!(nasz.czytaj.read_u8().await.is_err() && nasz.pisz.write(b"x").await.is_err() && nasz.pisz.shutdown().await.is_err());
    // W kolejce do wysłania były megabajty. Przez przekaźnik nie poszło z nich nic, tylko listy i ich potwierdzenia.
    assert!(a.list(b.ja, "listy idą dalej").await);
    tokio::time::sleep(S(3)).await;
    let przekaznikiem = p.ile() - przed;
    println!("zerwane po {po_ilu:?} ({blad}), wysłane {}, przez przekaźnik {przekaznikiem} B", wyslane.load(Relaxed));
    assert!(wyslane.load(Relaxed) - odebrane.load(Relaxed) > 1 << 20, "było co przeciekać");
    assert!(przekaznikiem < 256 << 10, "przez przekaźnik poszło {przekaznikiem} B");
    l.tnij(false);
    az(S(15), "droga wprost wraca", || a.wprost(b.ja)).await;
    let (mut nasz, mut ich) = otworz(&a, &mut b).await;
    nasz.pisz.write_all(b"od nowa").await.expect("nowy strumień działa");
    nasz.pisz.shutdown().await.expect("koniec");
    drop(nasz);
    let mut calosc = vec![];
    ich.czytaj.read_to_end(&mut calosc).await.expect("cały");
    assert_eq!(calosc, b"od nowa");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn porzucony_strumien_jest_zerwany_a_skonczony_dochodzi_caly() {
    let (a, mut b, _l, _p) = para(Opis { mbit: 50.0, ..Opis::default() }).await;
    let (mut nasz, mut ich) = otworz(&a, &mut b).await;
    let dane: Vec<u8> = (0..3_000_000u32).map(|i| i as u8).collect();
    let (dane2, pisz) = (dane.clone(), &mut nasz.pisz);
    let mut calosc = vec![];
    let (w, o) = tokio::join!(
        async {
            pisz.write_all(&dane2).await?;
            pisz.shutdown().await
        },
        ich.czytaj.read_to_end(&mut calosc)
    );
    w.expect("wysłane");
    o.expect("odebrane");
    assert!(calosc == dane);
    ich.pisz.write_all(b"mam").await.expect("odpowiedź");
    ich.pisz.shutdown().await.expect("koniec");
    drop(ich);
    let mut odp = vec![];
    nasz.czytaj.read_to_end(&mut odp).await.expect("odpowiedź");
    assert_eq!(odp, b"mam");

    let (nasz, mut ich) = otworz(&a, &mut b).await;
    drop(nasz);
    assert!(ich.czytaj.read_to_end(&mut vec![]).await.is_err(), "porzucony nadawca to nie koniec pliku");

    // Porzucony czytelnik zatrzymuje pisarza po drugiej stronie.
    let (mut nasz, ich) = otworz(&a, &mut b).await;
    let Strumien { pisz: _pisz, czytaj } = ich;
    drop(czytaj);
    let zapis = async { while nasz.pisz.write_all(&dane).await.is_ok() {} };
    tokio::time::timeout(S(5), zapis).await.expect("pisarz widzi, że nikt nie czyta");

    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Strumień trzyma już ktoś poza siecią, a dane czekają w buforze. Po powrocie z `osoby()` nie da się ich przeczytać.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wstrzymanie_zamyka_strumienie_ktore_ktos_trzyma() {
    let (a, mut b, _l, p) = para(Opis::default()).await;
    for runda in 0..15 {
        let glowne = |x: &Strona, y: &Strona| x.osoba(y.ja).and_then(|o| o.lacza(crate::osoba::Tor::Dom).0);
        let zgodne = || a.wprost(b.ja) && b.wprost(a.ja) && glowne(&a, &b) == glowne(&b, &a);
        az(S(15), "to samo połączenie po obu stronach", zgodne).await;
        let mut trzymane = vec![];
        for _ in 0..4 {
            let (mut nasz, ich) = otworz(&a, &mut b).await;
            nasz.pisz.write_all(&[5u8; 300 << 10]).await.expect("wysłane");
            trzymane.push((nasz, ich));
        }
        tokio::time::sleep(MS(80)).await;
        b.siec.osoby(vec![]).await;
        for (_, ich) in &mut trzymane {
            // Tylko jedno zajrzenie, bez czekania: strażnik strumienia mógłby zdążyć i zasłonić błąd.
            let mut bajt = [0];
            let mut bufor = tokio::io::ReadBuf::new(&mut bajt);
            let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
            let odczyt = tokio::io::AsyncRead::poll_read(std::pin::Pin::new(&mut ich.czytaj), &mut cx, &mut bufor);
            assert!(matches!(odczyt, std::task::Poll::Ready(Err(_))), "runda {runda}: {odczyt:?}, {} B", bufor.filled().len());
            assert!(ich.pisz.write(b"x").await.is_err());
        }
        b.siec.osoby(vec![znajomy(&a.wezel.tozsamosc, Some(&p.url))]).await;
        a.siec.obudz();
    }
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

fn kwantyl(v: &[Duration], q: f64) -> Duration {
    v[((v.len() - 1) as f64 * q) as usize]
}

async fn mierz_listy(a: &Strona, b: &Strona, ile: usize) -> Vec<Duration> {
    let mut czasy = vec![];
    for _ in 0..ile {
        let t = Instant::now();
        a.siec.list(b.ja, Bytes::from(vec![b'x'; 300])).await.expect("list");
        czasy.push(t.elapsed());
        tokio::time::sleep(MS(20)).await;
    }
    czasy.sort();
    czasy
}

/// Jeden strumień i cztery naraz, bo tyle kawałków jest w drodze przy prawdziwym pliku.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn duzy_plik_nie_zatrzymuje_listow() {
    tokio::join!(listy_obok_pliku(1), listy_obok_pliku(4));
}

async fn listy_obok_pliku(strumieni: usize) {
    let mbit = 60.0;
    let (a, mut b, _l, _p) = para(Opis { mbit, opoznienie: MS(10), kolejka: MS(300) }).await;
    let spokojnie = mierz_listy(&a, &b, 50).await;
    let odebrane = Arc::new(AtomicU64::new(0));
    let mut zadania = vec![];
    for _ in 0..strumieni {
        let (nasz, ich) = otworz(&a, &mut b).await;
        zadania.push((lej(nasz, Arc::default()), wylewaj(ich, odebrane.clone())));
    }
    tokio::time::sleep(S(3)).await;
    let (t, bylo) = (Instant::now(), odebrane.load(Relaxed));
    let z_plikiem = mierz_listy(&a, &b, 200).await;
    let predkosc = (odebrane.load(Relaxed) - bylo) as f64 * 8.0 / 1e6 / t.elapsed().as_secs_f64();
    println!(
        "strumieni {strumieni}: spokojnie {:?}, z plikiem mediana {:?}, 95 % {:?}, 99 % {:?}, plik {predkosc:.1} z {mbit} Mb/s",
        kwantyl(&spokojnie, 0.5),
        kwantyl(&z_plikiem, 0.5),
        kwantyl(&z_plikiem, 0.95),
        kwantyl(&z_plikiem, 0.99)
    );
    assert!(kwantyl(&z_plikiem, 0.95) < kwantyl(&spokojnie, 0.5) + MS(45), "listy czekają na plik");
    assert!(predkosc > mbit * 0.75, "plik nie wykorzystuje łącza");
    // Zapas też by je uratował, ale tu chodzi o to, że nie był potrzebny.
    let glowna = a.osoba(b.ja).and_then(|o| o.trasy().glowna).expect("główna droga");
    assert!(!glowna.podejrzane.load(Relaxed) && b.skrzynka.ile() < 260, "listy szły zapasem");
    for (pisarz, czytelnik) in zadania {
        pisarz.abort();
        czytelnik.abort();
    }
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn predkosc_przelacza_sie_w_trakcie_pliku() {
    let (a, mut b, _l, _p) = para(Opis { mbit: 80.0, opoznienie: MS(10), kolejka: MS(150) }).await;
    let (nasz, ich) = otworz(&a, &mut b).await;
    let odebrane = Arc::new(AtomicU64::new(0));
    let (pisarz, czytelnik) = (lej(nasz, Arc::default()), wylewaj(ich, odebrane.clone()));
    let mbit = async |p: Predkosc| {
        a.siec.predkosc(b.ja, p);
        tokio::time::sleep(S(2)).await;
        let (t, bylo) = (Instant::now(), odebrane.load(Relaxed));
        let mut listy = mierz_listy(&a, &b, 60).await;
        listy.sort();
        ((odebrane.load(Relaxed) - bylo) as f64 * 8.0 / 1e6 / t.elapsed().as_secs_f64(), kwantyl(&listy, 0.5))
    };
    let grzeczna = mbit(Predkosc::Grzeczna).await;
    let limit = mbit(Predkosc::NajwyzejMbit(10)).await;
    let pelna = mbit(Predkosc::Pelna).await;
    let znow = mbit(Predkosc::Grzeczna).await;
    println!("grzeczna {grzeczna:?}, limit 10 {limit:?}, pełna {pelna:?}, znów grzeczna {znow:?}");
    assert!(grzeczna.0 > 55.0 && pelna.0 > 55.0 && znow.0 > 55.0);
    assert!((6.0..11.0).contains(&limit.0), "limit 10 Mb/s, wyszło {}", limit.0);
    assert!(pelna.1 > znow.1 + MS(20), "pełna prędkość robi kolejkę, a grzeczna ją likwiduje");
    pisarz.abort();
    czytelnik.abort();
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Druga linia obrony: nawet gdyby strażnicy obu stron się spóźnili, dane czekają na swoją drogę i nie idą
/// przekaźnikiem. Udaje je list, bo strumienia listu nikt nie pilnuje i doszedłby, gdyby tylko mógł.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn dane_pliku_sa_przywiazane_do_drogi() {
    let (a, b, l, p) = para(Opis { mbit: 80.0, ..Opis::default() }).await;
    let glowna = a.osoba(b.ja).and_then(|o| o.trasy().glowna).expect("główna droga");
    let droga = glowna.wprost().expect("droga wprost");
    let mut strumienie = vec![];
    for przywiazany in [true, false] {
        let (s, r) = glowna.p.open_bi().await.expect("strumień");
        let mut s = crate::strumien::Zrywany::nowy(s);
        if przywiazany {
            assert!(crate::plik::przywiaz(&s, droga));
        }
        s.write_all(&[crate::ramka::LIST]).await.expect("rodzaj");
        strumienie.push((s, r));
    }
    tokio::time::sleep(MS(200)).await;
    l.tnij(true);
    let przed = p.ile();
    // Mniej niż okno strumienia, żeby całość od razu trafiła do bufora.
    let granica = 1 << 20;
    for ((s, _), znak) in strumienie.iter_mut().zip(*b"pw") {
        // Bez rodzaju, bo ten już poszedł.
        crate::ramka::wyslij(s, None, Bytes::from(vec![znak; granica]), granica).await.expect("w buforze");
    }
    az(S(30), "wolny list przeszedł przekaźnikiem", || b.skrzynka.ile() == 1).await;
    tokio::time::sleep(S(2)).await;
    let doszly: Vec<u8> = b.skrzynka.listy.lock().expect("listy").iter().map(|(_, t)| t[0]).collect();
    println!("przez przekaźnik {} B", p.ile() - przed);
    assert_eq!(doszly, [b'w'], "przywiązany miał zostać");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Skończony i porzucony strumień, który utknął na martwej drodze, trzymałby miejsce na wysyłkę i zatrzymał listy.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn skonczony_plik_na_martwej_drodze_nie_blokuje_listow() {
    let (a, mut b, l, _p) = para(Opis { mbit: 80.0, ..Opis::default() }).await;
    let koniec = Arc::new(AtomicBool::new(false));
    let mut ich = vec![];
    let mut zadania = tokio::task::JoinSet::new();
    for _ in 0..4 {
        let (nasz, i) = otworz(&a, &mut b).await;
        ich.push(i);
        let koniec = koniec.clone();
        zadania.spawn(async move {
            let mut nasz = nasz;
            let porcja = vec![1u8; 256 << 10];
            while !koniec.load(Relaxed) && matches!(tokio::time::timeout(MS(300), nasz.pisz.write_all(&porcja)).await, Ok(Ok(()))) {}
            let _ = nasz.pisz.shutdown().await;
        });
    }
    // Nikt nie czyta, więc bufory po obu stronach są pełne. Listy mają mieć swoje miejsce mimo to.
    zadania.join_all().await;
    for _ in 0..5 {
        let t = Instant::now();
        assert!(a.list(b.ja, "obok pełnych buforów").await);
        assert!(t.elapsed() < MS(150), "{:?}", t.elapsed());
    }
    assert!(!a.osoba(b.ja).and_then(|o| o.trasy().glowna).expect("główna droga").podejrzane.load(Relaxed));
    l.tnij(true);
    tokio::time::sleep(S(7)).await;
    for i in 0..5 {
        let t = Instant::now();
        assert!(a.list(b.ja, "nadal idzie").await, "list {i}");
        assert!(t.elapsed() < S(1));
    }
    for mut i in ich {
        let koniec = tokio::time::timeout(S(3), i.czytaj.read_to_end(&mut vec![])).await;
        assert!(koniec.expect("odbiorca widzi zerwanie").is_err());
    }
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}
