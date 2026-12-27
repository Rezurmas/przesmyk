use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use bytes::Bytes;
use tokio::task::JoinSet;
use wspolne::{
    Klucz,
    styki::{BladSieci, Przeszkoda, ZdarzenieSieci},
};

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
    let l = Lacze::nowe(opis);
    let (_, a, b) = poznani(std::slice::from_ref(&p.url), (l.a.clone(), l.b.clone()), Czasy::default()).await;
    gotowe(&a, &b).await;
    Para { a, b, l, p }
}

impl Para {
    async fn koniec(self) {
        tokio::join!(self.a.siec.zamknij(), self.b.siec.zamknij());
    }
}

fn jedno_na_tor(a: &Strona, b: Klucz) -> bool {
    let o = a.osoba(b).expect("osoba");
    [crate::osoba::Tor::Dom, crate::osoba::Tor::Zapas].iter().all(|t| o.lacza(*t).1.len() == 1)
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

/// Oba tory gotowe, druga strona przyjmuje listy powoli, a nadawca trzyma się jednej drogi, żeby dało się je policzyć.
async fn powolna(czasy: Czasy) -> (Przekaznik, Strona, Strona) {
    let p = Przekaznik::nowy(MS(1)).await;
    let (_, a, b) = poznani(std::slice::from_ref(&p.url), (petla(), petla()), Czasy { zapas_po: S(60), ..czasy }).await;
    gotowe(&a, &b).await;
    (p, a, b)
}

async fn gotowe(a: &Strona, b: &Strona) {
    az(S(20), "oba tory", || a.wprost(b.ja) && b.wprost(a.ja) && a.ma_zapas(b.ja) && b.ma_zapas(a.ja)).await;
    // Dodatkowe połączenia z początku mają zniknąć, żeby list naprawdę miał tylko dwie drogi.
    az(S(10), "jedno połączenie na tor", || jedno_na_tor(a, b.ja) && jedno_na_tor(b, a.ja)).await;
}

fn naraz(a: &Strona, do_kogo: Klucz, ile: usize, slowo: &str) -> JoinSet<bool> {
    let mut w_toku = JoinSet::new();
    for i in 0..ile {
        let (siec, tresc) = (a.siec.clone(), Bytes::from(format!("{slowo} {i}")));
        w_toku.spawn(async move { siec.list(do_kogo, tresc).await.is_ok() });
    }
    w_toku
}

/// Każdy list zostawia w bazie wiersz na zawsze. Zapas jest duży, ale po nim listy wchodzą powoli i żaden nie ginie.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn po_wielkim_zapasie_listy_wchodza_powoli() {
    let (p, a, mut b) = powolna(Czasy { listow_od_reki: 10, list_co: S(1), ..Czasy::default() }).await;
    let start = Instant::now();
    let w_granicy = |b: &Strona| {
        let (ile, wolno) = (b.skrzynka.ile() as f64, 10.0 + start.elapsed().as_secs_f64());
        assert!(ile <= wolno, "weszło {ile}, a wolno {wolno}");
    };
    assert!(naraz(&a, b.ja, 10, "zapas").join_all().await.iter().all(|w| *w));
    assert!(start.elapsed() < S(5), "zapas wchodzi od ręki: {:?}", start.elapsed());
    let czekaja = naraz(&a, b.ja, 6, "ponad zapas");
    tokio::time::sleep(MS(300)).await;
    // Czekające listy nie trzymają niczego innego.
    a.wezel.ustaw_przeszkode(Some(Przeszkoda::Vpn));
    let slyszy = |z: &ZdarzenieSieci| matches!(z, ZdarzenieSieci::Przeszkoda { kto: Some(_), co: Some(_) });
    b.zdarzenie(S(3), slyszy).await.expect("wiadomość sterująca wyprzedza listy");
    let mut nasz = a.siec.plik(b.ja).await.expect("strumień pliku");
    tokio::io::AsyncWriteExt::write_all(&mut nasz.pisz, b"!").await.expect("pierwszy bajt");
    tokio::time::timeout(S(2), b.pliki.recv()).await.expect("plik też wyprzedza listy");
    w_granicy(&b);
    assert!(czekaja.join_all().await.iter().all(|w| *w), "żaden list nie przepadł");
    assert_eq!(b.skrzynka.ile(), 16);
    w_granicy(&b);
    // Nowe połączenie nie daje nowego zapasu.
    let polaczona = |x: &Strona, y: Klucz| x.osoba(y).is_some_and(|o| o.polaczona());
    a.siec.osoby(vec![]).await;
    az(S(10), "zerwanie", || !polaczona(&b, a.ja)).await;
    a.siec.osoby(vec![znajomy(&b.wezel.tozsamosc, Some(&p.url))]).await;
    az(S(20), "połączenie od nowa", || polaczona(&a, b.ja) && polaczona(&b, a.ja)).await;
    // Więcej, niż mogło się uzbierać przez cały czas próby, ale po trochu, żeby nadawca się doczekał.
    let mut jeszcze = start.elapsed().as_secs() as usize + 2;
    while jeszcze > 0 {
        jeszcze -= naraz(&a, b.ja, jeszcze.min(5), "po powrocie").join_all().await.iter().filter(|w| **w).count();
        w_granicy(&b);
    }
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Nadawca po kilku sekundach rezygnuje i wysyła od nowa. Porzucone listy nie mogą zabierać miejsca tym, na które ktoś
/// jeszcze czeka, bo wtedy nie doszedłby żaden.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn porzucony_list_oddaje_miejsce_w_kolejce() {
    let (_p, a, b) = powolna(Czasy { listow_od_reki: 1, list_co: S(3), list_granica: S(1), ..Czasy::default() }).await;
    assert!(a.list(b.ja, "pierwszy").await);
    assert!(naraz(&a, b.ja, 5, "porzucony").join_all().await.iter().all(|w| !*w), "nie ma dla nich miejsca");
    let od = Instant::now();
    while !a.list(b.ja, "nowy").await {
        assert!(od.elapsed() < S(15), "nowy list stoi za porzuconymi");
    }
    let listy: Vec<_> = b.skrzynka.listy.lock().expect("listy").iter().map(|(_, t)| t.clone()).collect();
    assert!(listy.iter().all(|t| !t.starts_with(b"porzucony")), "{listy:?}");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn czekajace_listy_nie_trzymaja_wstrzymania_ani_zamkniecia() {
    for wstrzymanie in [true, false] {
        let (_p, a, b) = powolna(Czasy { listow_od_reki: 1, list_co: S(3600), ..Czasy::default() }).await;
        assert!(a.list(b.ja, "pierwszy").await);
        let czekaja = naraz(&a, b.ja, 5, "czekający");
        tokio::time::sleep(MS(500)).await;
        let od = Instant::now();
        if wstrzymanie {
            b.siec.osoby(vec![]).await;
        } else {
            b.siec.zamknij().await;
        }
        assert!(od.elapsed() < S(2), "wstrzymanie: {wstrzymanie}, czekało na listy {:?}", od.elapsed());
        assert!(czekaja.join_all().await.iter().all(|w| !*w));
        assert_eq!(b.skrzynka.ile(), 1);
        tokio::join!(a.siec.zamknij(), b.siec.zamknij());
    }
}
