use std::{sync::atomic::Ordering::Relaxed, time::Duration};

use iroh::Watcher;
use wspolne::styki::ZdarzenieSieci;

use super::{lacze::Przekaznik, strona::*};
use crate::{czasy::Czasy, osoba::Tor};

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
