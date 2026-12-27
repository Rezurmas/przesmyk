use std::{sync::atomic::Ordering::Relaxed, time::Duration};

use iroh::Watcher;
use wspolne::styki::ZdarzenieSieci;

use super::{lacze::Przekaznik, strona::*};
use crate::{czasy::Czasy, osoba::Tor, sterowanie::Sterowanie};

const S: fn(u64) -> Duration = Duration::from_secs;
const MS: fn(u64) -> Duration = Duration::from_millis;

fn domy(s: &Strona) -> Vec<iroh::RelayUrl> {
    [&s.wezel.punkty.dom, &s.wezel.punkty.drzwi]
        .iter()
        .flat_map(|p| p.home_relay_status().get())
        .filter(|x| x.is_connected())
        .map(|x| x.url().clone())
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn oboje_przenosza_sie_do_najblizszego_a_potem_od_milczacego() {
    let (daleki, bliski) = (Przekaznik::nowy(MS(90)).await, Przekaznik::nowy(MS(1)).await);
    let (ta, tb) = dwoje();
    let urle = [daleki.url.clone(), bliski.url.clone()];
    let czasy = Czasy { przekazniki_co: S(2), przekaznik_granica: S(1), przenosiny_co: S(3), ..Czasy::default() };
    let (ga, gb) = bez_drogi_wprost();
    let mut a = strona(&ta, ga, &urle, czasy.clone()).await;
    let b = strona(&tb, gb, &urle, czasy).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&daleki.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&daleki.url))]).await;
    let oboje_przy =
        |url: &iroh::RelayUrl| [&a, &b].iter().all(|x| x.wezel.przekaznik().url == *url && domy(x) == [url.clone(), url.clone()]);
    az(S(15), "oboje przy bliskim, na obu punktach", || oboje_przy(&bliski.url)).await;
    assert_eq!(a.wezel.zmiany.przekaznik.load(Relaxed), 1, "zaczęliśmy od pierwszego na liście i przenieśliśmy się raz");
    az(S(15), "połączenie", || a.osoba(b.ja).is_some_and(|o| o.polaczona()) && b.osoba(a.ja).is_some_and(|o| o.polaczona())).await;
    // Połączenia, które powstały przy dalekim, też się przenoszą, jedno po drugim.
    let droga = |tor| a.osoba(b.ja).and_then(|o| o.glowne(tor)).and_then(|l| l.przekaznik());
    az(S(20), "oba tory przez bliski", || [Tor::Dom, Tor::Zapas].iter().all(|t| droga(*t).as_ref() == Some(&bliski.url))).await;
    assert!(a.list(b.ja, "po przeprowadzce").await);
    bliski.tnij(true);
    az(S(20), "powrót do tego, który odpowiada", || oboje_przy(&daleki.url)).await;
    let od = std::time::Instant::now();
    while !a.list(b.ja, "po awarii").await {
        assert!(od.elapsed() < S(20), "listy nie wróciły po awarii przekaźnika");
        tokio::time::sleep(MS(200)).await;
    }
    // Silnik ma się dowiedzieć, gdzie szukać tej osoby po następnym starcie.
    let szukany = bliski.url.to_string();
    let adres = |z: &ZdarzenieSieci| matches!(z, ZdarzenieSieci::Adres { przekaznik: Some(u), .. } if *u == szukany);
    a.zdarzenie(S(1), adres).await.expect("zgłoszony przekaźnik znajomego");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Kto postawi własny przekaźnik i go nam poda, nie może przez nas poznać adresu IP naszych znajomych.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn cudzy_przekaznik_nie_idzie_do_innych_znajomych() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (_, a, b) = poznani(std::slice::from_ref(&p.url), (petla(), petla()), Czasy::default()).await;
    let u_niego = || b.osoba(a.ja).expect("osoba").czasy_do_przekaznikow();
    az(S(15), "połączenie i pierwszy pomiar", || a.osoba(b.ja).is_some_and(|o| o.polaczona()) && !a.wezel.przekaznik().czasy.is_empty())
        .await;
    let cudzy: iroh::RelayUrl = "https://obcy.example.org".parse().expect("adres");
    let czasy = [(p.url.clone(), 7777), (cudzy.clone(), 1)].into();
    a.wezel.ustaw_przekaznik(crate::wezel::NaszPrzekaznik { url: p.url.clone(), czasy });
    a.wezel.powiedz_o_przekazniku();
    az(S(5), "nowe czasy", || u_niego().get(&p.url) == Some(&7777)).await;
    assert!(!u_niego().contains_key(&cudzy), "cudzy przekaźnik poszedł dalej");
    assert_eq!(a.wezel.powitanie(wspolne::Nr::losowy(), false).czasy, [(p.url.to_string(), 7777)], "w powitaniu też go nie ma");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Znajomy z wersją 0.1.1 podaje nam czasy do przekaźników swoich znajomych. Pomiar pokazałby im nasz adres IP.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn przekaznikow_od_znajomego_nie_mierzymy_ale_przez_jego_dom_dzwonimy() {
    let (nasz, obcy) = (Przekaznik::nowy(MS(1)).await, Przekaznik::nowy(MS(1)).await);
    let (ta, tb) = dwoje();
    let a = strona(&ta, petla(), std::slice::from_ref(&nasz.url), Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, None)]).await;
    let on = a.osoba(tb.klucz()).expect("osoba");
    let zmierzone = || !a.wezel.przekaznik().czasy.is_empty();
    az(S(10), "pierwszy pomiar", zmierzone).await;
    on.udawaj_przekazniki(None, [(nasz.url.clone(), 5), (obcy.url.clone(), 1)].into());
    a.wezel.ustaw_przekaznik(crate::wezel::NaszPrzekaznik { url: nasz.url.clone(), czasy: Default::default() });
    a.wezel.zmierz.notify_one();
    az(S(10), "drugi pomiar", zmierzone).await;
    assert_eq!(obcy.ile(), 0, "połączyliśmy się z przekaźnikiem, który podał znajomy");
    assert!(a.wezel.przekaznik().czasy.into_keys().eq([nasz.url.clone()]));

    // Dom tej osoby to co innego. Tylko tam da się do niej dodzwonić, choć na naszej liście go nie ma.
    let b = strona(&tb, petla(), std::slice::from_ref(&obcy.url), Czasy::default()).await;
    b.siec.osoby(vec![znajomy(&ta, None)]).await;
    on.udawaj_przekazniki(Some(obcy.url.clone()), Default::default());
    a.siec.obudz();
    az(S(20), "połączenie przez jego przekaźnik", || a.wprost(b.ja) && a.ma_zapas(b.ja)).await;
    assert!(a.list(b.ja, "do osoby z własnym przekaźnikiem").await);
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Dwie strony przy pierwszym przekaźniku i ktoś, kto w imieniu B mówi stronie A, który z nich jest mu bliższy.
async fn zachwalane(czasy: Czasy) -> ([Przekaznik; 2], Strona, Strona, impl Fn(u64, usize)) {
    let p = [Przekaznik::nowy(MS(1)).await, Przekaznik::nowy(MS(5)).await];
    let urle = [p[0].url.clone(), p[1].url.clone()];
    let (_, a, b) = poznani(&urle, (petla(), petla()), czasy).await;
    az(S(20), "połączenie i pomiar", || a.wprost(b.ja) && b.wprost(a.ja) && a.wezel.przekaznik().czasy.len() == 2).await;
    assert_eq!(a.wezel.przekaznik().url, urle[0]);
    let on = b.osoba(a.ja).expect("osoba");
    let chwal = move |i, ktory| {
        let czasy = (0..2).map(|k| (urle[k].to_string(), if k == ktory { 0 } else { 10_000 })).collect();
        on.powiedz(&Sterowanie::Przekaznik { kolejny: u64::MAX / 4 + i, url: urle[0].to_string(), czasy });
    };
    (p, a, b, chwal)
}

/// Każde przenosiny to nowy przekaźnik dla wszystkich znajomych, więc jeden z nich nie może nimi rządzić.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn znajomy_nie_przerzuca_nas_miedzy_przekaznikami() {
    let czasy = Czasy { dom_co: S(3600), przekazniki_co: S(2), przekaznik_granica: S(1), ..Czasy::default() };
    let (p, a, b, chwal) = zachwalane(czasy).await;
    for i in 1..=60 {
        chwal(i, i as usize % 2);
        tokio::time::sleep(MS(50)).await;
    }
    assert_eq!(a.wezel.zmiany.przekaznik.load(Relaxed), 1, "tyle razy zmieniliśmy dom");
    assert_eq!(a.wezel.przekaznik().url, p[1].url);
    p[1].tnij(true);
    az(S(20), "od milczącego uciekamy bez czekania", || a.wezel.przekaznik().url == p[0].url).await;
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn odlozone_przenosiny_w_koncu_dochodza_do_skutku() {
    let (p, a, b, chwal) = zachwalane(Czasy { dom_co: S(3), ..Czasy::default() }).await;
    chwal(1, 1);
    az(S(2), "pierwsze przenosiny od razu", || a.wezel.przekaznik().url == p[1].url).await;
    chwal(2, 0);
    tokio::time::sleep(S(1)).await;
    assert_eq!(a.wezel.przekaznik().url, p[1].url, "drugie za szybko");
    az(S(14), "drugie po przerwie", || a.wezel.przekaznik().url == p[0].url).await;
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Żywa droga wprost nie może ukryć tego, że nowe osoby już do nas nie dojdą.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn martwy_przekaznik_jest_zmieniany_od_razu_mimo_drogi_wprost() {
    let (bliski, dalszy) = (Przekaznik::nowy(MS(1)).await, Przekaznik::nowy(MS(60)).await);
    let (_, a, b) = poznani(&[bliski.url.clone(), dalszy.url.clone()], (petla(), petla()), Czasy::default()).await;
    let oboje_przy = |url: &iroh::RelayUrl| [&a, &b].iter().all(|x| domy(x) == [url.clone(), url.clone()]);
    az(S(20), "droga wprost i dom przy bliskim", || a.wprost(b.ja) && b.wprost(a.ja) && oboje_przy(&bliski.url)).await;
    az(S(20), "oba zmierzone", || [&a, &b].iter().all(|x| x.wezel.przekaznik().czasy.len() == 2)).await;
    bliski.tnij(true);
    let ile = az(S(35), "oboje przy drugim", || oboje_przy(&dalszy.url)).await;
    println!("nowy przekaźnik po {ile:?}");
    assert!(a.wprost(b.ja) && b.wprost(a.ja), "próba dotyczy żywej drogi wprost");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Przekaźnik pomocniczy tylko mówi, jaki mamy adres. Choćby był szybszy, domem zostaje ten wybrany.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn pomocniczy_przekaznik_nie_zostaje_domem() {
    let (nasz, szybszy) = (Przekaznik::nowy(MS(60)).await, Przekaznik::nowy(MS(0)).await);
    let (ta, _) = dwoje();
    let a = strona(&ta, petla(), std::slice::from_ref(&nasz.url), Czasy::default()).await;
    az(S(10), "dom", || domy(&a).len() == 2).await;
    a.wezel.punkty.pomocnicze(vec![std::sync::Arc::new(iroh::RelayConfig::new(szybszy.url.clone(), None))]).await;
    let zmierzony = || {
        a.wezel
            .punkty
            .dom
            .net_report()
            .get()
            .is_some_and(|r| r.relay_latency.iter().any(|(_, u, _)| *u == szybszy.url || u.as_str().contains("pomoc")))
    };
    az(S(15), "pomocniczy zmierzony", zmierzony).await;
    for _ in 0..30 {
        assert_eq!(domy(&a), [nasz.url.clone(), nasz.url.clone()]);
        tokio::time::sleep(MS(100)).await;
    }
    a.siec.zamknij().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
#[ignore = "łączy się z publicznymi przekaźnikami w internecie"]
async fn publiczne_przekazniki_odpowiadaja_na_pomiar() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, _) = dwoje();
    let a = strona(&ta, petla(), std::slice::from_ref(&p.url), Czasy::default()).await;
    let dom = &a.wezel.punkty.dom;
    let adresy = crate::Przekazniki::publiczne().adresy();
    let (dns, tls) = (dom.dns_resolver().expect("dns").clone(), dom.tls_config().clone());
    let czasy = crate::przekazniki::zmierz_wszystkie(adresy.clone(), dns, tls, S(5)).await;
    println!("odpowiada {} z {}: {:?} ms", czasy.len(), adresy.len(), czasy.values().collect::<Vec<_>>());
    assert!(!czasy.is_empty());
    a.siec.zamknij().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn brak_internetu_jest_zglaszany_i_odwolywany() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, _) = dwoje();
    let mut a = strona(&ta, petla(), std::slice::from_ref(&p.url), Czasy::default()).await;
    let internet = |chce: bool| move |z: &ZdarzenieSieci| matches!(z, ZdarzenieSieci::Internet { jest } if *jest == chce);
    a.zdarzenie(S(10), internet(true)).await.expect("jest");
    p.tnij(true);
    a.zdarzenie(S(15), internet(false)).await.expect("nie ma");
    p.tnij(false);
    a.zdarzenie(S(30), internet(true)).await.expect("wrócił");
    a.siec.zamknij().await;
}
