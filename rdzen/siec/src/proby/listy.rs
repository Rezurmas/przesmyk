use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use bytes::Bytes;
use wspolne::{Klucz, styki::BladSieci};

use super::{
    lacze::{Lacze, Opis, Przekaznik},
    strona::*,
};
use crate::czasy::Czasy;

const S: fn(u64) -> Duration = Duration::from_secs;
const MS: fn(u64) -> Duration = Duration::from_millis;

struct Para {
    a: Strona,
    b: Strona,
    l: Lacze,
    p: Przekaznik,
}

async fn para(opis: Opis, przekaznik: Duration) -> Para {
    let p = Przekaznik::nowy(przekaznik).await;
    let (ta, tb) = dwoje();
    let l = Lacze::nowe(opis);
    let urle = [p.url.clone()];
    let a = strona(&ta, l.a.clone(), &urle, Czasy::default()).await;
    let b = strona(&tb, l.b.clone(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(20), "oba tory", || a.wprost(b.ja) && b.wprost(a.ja) && a.ma_zapas(b.ja) && b.ma_zapas(a.ja)).await;
    // Dodatkowe połączenia z początku mają zniknąć, żeby list naprawdę miał tylko dwie drogi.
    az(S(10), "jedno połączenie na tor", || {
        let o = a.osoba(b.ja).expect("osoba");
        [crate::osoba::Tor::Dom, crate::osoba::Tor::Zapas].iter().all(|t| o.lacza(*t).1.len() == 1)
    })
    .await;
    Para { a, b, l, p }
}

impl Para {
    async fn koniec(self) {
        tokio::join!(self.a.siec.zamknij(), self.b.siec.zamknij());
    }
}

fn podejrzana(a: &Strona, b: Klucz) -> bool {
    a.osoba(b).and_then(|o| o.trasy().glowna).is_some_and(|g| g.podejrzane.load(Relaxed))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn zapas_ratuje_list_gdy_glowna_milknie() {
    let x = para(Opis::default(), MS(10)).await;
    assert!(x.a.list(x.b.ja, "rozgrzewka").await);
    // Listy co 20 ms przez całą przygodę: najdłuższy z nich to przerwa, jaką widzi człowiek.
    let koniec = Arc::new(AtomicBool::new(false));
    let nadawca = {
        let (siec, ja, koniec) = (x.a.siec.clone(), x.b.ja, koniec.clone());
        tokio::spawn(async move {
            let mut w_toku = tokio::task::JoinSet::new();
            while !koniec.load(Relaxed) {
                let siec = siec.clone();
                w_toku.spawn(async move {
                    let t = Instant::now();
                    siec.list(ja, Bytes::from_static(b"list")).await.map(|_| t.elapsed())
                });
                tokio::time::sleep(MS(20)).await;
            }
            w_toku.join_all().await
        })
    };
    tokio::time::sleep(MS(500)).await;
    x.l.tnij(true);
    tokio::time::sleep(S(9)).await;
    x.l.tnij(false);
    tokio::time::sleep(S(3)).await;
    koniec.store(true, Relaxed);
    let wyniki = nadawca.await.expect("nadawca");
    let nieudane = wyniki.iter().filter(|w| w.is_err()).count();
    let najdluzszy = wyniki.iter().filter_map(|w| w.as_ref().ok()).max().copied().expect("listy");
    println!("listów {}, najdłuższy {najdluzszy:?}", wyniki.len());
    assert_eq!(nieudane, 0);
    assert!(najdluzszy < S(1), "{najdluzszy:?}");
    x.koniec().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn po_wpadce_listy_ida_obiema() {
    let x = para(Opis::default(), MS(10)).await;
    assert!(x.a.list(x.b.ja, "zwykły").await);
    tokio::time::sleep(MS(300)).await;
    assert!(!podejrzana(&x.a, x.b.ja));
    assert_eq!(x.b.skrzynka.ile(), 1, "zdrowa główna droga nie potrzebuje zapasu");

    x.l.tnij(true);
    let czas = async |tresc: &str| {
        let t = Instant::now();
        assert!(x.a.list(x.b.ja, tresc).await);
        t.elapsed()
    };
    let pierwszy = czas("wpadka").await;
    assert!(pierwszy >= MS(150) && podejrzana(&x.a, x.b.ja), "{pierwszy:?}");
    let drugi = czas("po wpadce").await;
    assert!(drugi < MS(130), "drugi list nie czeka na ciszę: {drugi:?}");

    x.l.tnij(false);
    // Zaległe listy dochodzą też główną drogą, a jej odpowiedź kończy podejrzenia.
    az(S(8), "główna znów odpowiada", || !podejrzana(&x.a, x.b.ja) && x.a.wprost(x.b.ja)).await;
    let bylo = x.b.skrzynka.ile();
    czas("znów zwykły").await;
    tokio::time::sleep(MS(300)).await;
    assert_eq!(x.b.skrzynka.ile(), bylo + 1);
    x.koniec().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn list_bez_zapisu_nie_dostaje_potwierdzenia() {
    let x = para(Opis::default(), MS(1)).await;
    x.b.skrzynka.bez_zapisu.store(true, Relaxed);
    let t = Instant::now();
    assert_eq!(x.a.siec.list(x.b.ja, Bytes::from_static(b"x")).await, Err(BladSieci::BrakPotwierdzenia));
    assert!(t.elapsed() < S(1), "odmowa zapisu przychodzi od razu, a nie po upływie czasu");
    assert_eq!(x.b.skrzynka.ile(), 1, "inną drogą byłoby tak samo");
    x.b.skrzynka.bez_zapisu.store(false, Relaxed);
    assert!(x.a.list(x.b.ja, "teraz się udało").await);
    let obcy = x.a.siec.list(Klucz::losowy(), Bytes::new()).await;
    assert_eq!(obcy, Err(BladSieci::PozaZasiegiem));
    x.koniec().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn duzy_list_i_sam_zapas() {
    let x = para(Opis { mbit: 20.0, ..Opis::default() }, MS(5)).await;
    let duzy = Bytes::from(vec![b'x'; wspolne::protokol::MAX_RAMKA]);
    assert_eq!(x.a.siec.list(x.b.ja, duzy.clone()).await.map(|o| o.len()), Ok(duzy.len()));
    // Gdy obie drogi wprost i przekaźnik głównego toru znikną, zostaje zapas. Po jednoczesnym dzwonieniu bywają przez
    // chwilę dwa połączenia, a wtedy drugie od razu zajmuje miejsce głównego.
    let o = x.a.osoba(x.b.ja).expect("osoba");
    assert!(o.trasy().glowna.is_some());
    while let Some(l) = o.trasy().glowna {
        l.p.close(crate::ramka::KOD_PRZERWANE, b"");
        o.padlo(&l);
    }
    assert!(x.a.list(x.b.ja, "samym zapasem").await);
    assert!(x.p.ile() > 0);
    x.koniec().await;
}
