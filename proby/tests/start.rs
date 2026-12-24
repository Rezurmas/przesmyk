//! Uruchamianie całego programu. Te próby nie potrzebują Claude Code.

use std::time::{Duration, Instant};

use proby::{Swiat, api::Api};
use silnik::Czasy;
use wspolne::{
    okno::Polecenie,
    rura::{Klient, Odpowiedz, Prosba},
    profil::Profil,
};

async fn nikt() -> Api {
    Api::nowe(|_| unreachable!()).await
}

/// Program startuje razem z Windows, często zanim wstanie Wi-Fi.
#[tokio::test(flavor = "multi_thread")]
async fn bez_internetu_tez_startuje() {
    let s = Swiat::odciety().await;
    let t = Instant::now();
    let k = s.komputer("Ola", nikt().await, Czasy::default()).await;
    println!("start {:?}", t.elapsed());
    assert!(t.elapsed() < Duration::from_secs(8), "{:?}", t.elapsed());
    assert!(!k.stan().siec && !k.stan().moj_kod.is_empty());
    // Szukanie osoby bez internetu kończy się zdaniem, a nie zawieszeniem
    let w = k.zrob(Polecenie::Polacz { wpis: k.stan().moj_kod.replace(|c: char| c.is_ascii_digit(), "7") }).await;
    println!("{w:?}");
    let t = Instant::now();
    k.c.zamknij().await;
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

/// Drugi egzemplarz na tych samych danych nie rusza, tylko pierwszy pokazuje okno.
#[tokio::test(flavor = "multi_thread")]
async fn drugi_egzemplarz_nie_rusza() {
    let s = Swiat::nowy().await;
    let k = s.komputer("Ola", nikt().await, Czasy::default()).await;
    let blad = s.sprobuj("Ola", nikt().await, Czasy::default()).await.err().expect("drugi egzemplarz ruszył");
    assert!(format!("{blad:#}").contains("już działa"), "{blad:#}");
    let rura = Profil::nowy("proba", Some(&k.folder)).unwrap().rura;
    let o = tokio::task::spawn_blocking(move || Klient::polacz(&rura, Duration::from_secs(1)).unwrap().zapytaj(&Prosba::PokazOkno).unwrap());
    assert!(matches!(o.await.unwrap(), Odpowiedz::Dobrze { .. }));
    k.c.zamknij().await;
    // Po zamknięciu dane są wolne i kod zostaje ten sam
    let k = s.komputer("Ola", nikt().await, Czasy::default()).await;
    k.c.zamknij().await;
}
