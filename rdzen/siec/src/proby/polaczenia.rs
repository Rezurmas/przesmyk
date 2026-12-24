use std::{sync::atomic::Ordering::Relaxed, time::Duration};

use bytes::Bytes;
use iroh::{
    Watcher,
    endpoint::{ConnectOptions, Connection},
};
use wspolne::{
    Klucz, Nr,
    protokol::{ALPN_DOM, ALPN_ZAPAS},
    styki::{BladSieci, Przeszkoda, StanLacza, ZdarzenieSieci},
    tozsamosc::{Punkt, Tozsamosc},
};

use super::{
    lacze::{Lacze, Opis, Przekaznik},
    strona::*,
};
use crate::{
    czasy::Czasy,
    osoba::Tor,
    powitanie::{self, Powitanie},
    predkosc::Pokretlo,
    ramka,
    strumien::Zrywany,
    transport,
};

const S: fn(u64) -> Duration = Duration::from_secs;
const MS: fn(u64) -> Duration = Duration::from_millis;

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn jednoczesny_start_na_petli_30_razy() {
    let p = Przekaznik::nowy(MS(1)).await;
    let mut proby = tokio::task::JoinSet::new();
    let jedna = |url: iroh::RelayUrl| async move {
        let (ta, tb) = dwoje();
        let (ga, gb) = (petla(), petla());
        let urle = [url.clone()];
        let (a, b) = tokio::join!(strona(&ta, ga, &urle, Czasy::default()), strona(&tb, gb, &urle, Czasy::default()));
        tokio::join!(a.siec.osoby(vec![znajomy(&tb, Some(&url))]), b.siec.osoby(vec![znajomy(&ta, Some(&url))]));
        let zgodne = |tor| {
            let (Some(x), Some(y)) = (a.osoba(b.ja), b.osoba(a.ja)) else { return false };
            let ((ga, la), (gb, lb)) = (x.lacza(tor), y.lacza(tor));
            ga.is_some() && ga == gb && la.len() == 1 && la == lb
        };
        let glowne = || [Tor::Dom, Tor::Zapas].map(|tor| [(&a, b.ja), (&b, a.ja)].map(|(x, y)| x.osoba(y).and_then(|o| o.lacza(tor).0)));
        az(S(20), "jedno wspólne połączenie na każdym torze", || {
            zgodne(Tor::Dom) && zgodne(Tor::Zapas) && a.wprost(b.ja) && b.wprost(a.ja)
        })
        .await;
        assert!(a.list(b.ja, "od a").await && b.list(a.ja, "od b").await);
        // Uzgodnione ma zostać uzgodnione, a nie tylko mignąć. Telefon drugiej strony, zaczęty w tej samej chwili, może się
        // spóźnić i na chwilę dołożyć połączenie, ale nie wolno mu przejąć rozmowy i zaraz ma zniknąć.
        let przed = glowne();
        tokio::time::sleep(MS(1500)).await;
        assert_eq!(glowne(), przed);
        az(S(10), "zostaje jedno", || zgodne(Tor::Dom) && zgodne(Tor::Zapas)).await;
        tokio::join!(a.siec.zamknij(), b.siec.zamknij());
    };
    for i in 0..30 {
        if i >= 6 {
            proby.join_next().await.expect("próba").expect("bez paniki");
        }
        proby.spawn(jedna(p.url.clone()));
    }
    while let Some(w) = proby.join_next().await {
        w.expect("bez paniki");
    }
}

/// Osoba, której nie rządzi nasz program: łączy się czystym iroh i mówi, co chce.
struct Spoza {
    punkt: iroh::Endpoint,
    t: Tozsamosc,
}

impl Spoza {
    async fn nowy(t: Tozsamosc, tor: Tor, przekaznik: &iroh::RelayUrl) -> Self {
        let ktory = if tor == Tor::Dom { Punkt::Dom } else { Punkt::Drzwi };
        let punkt = iroh::Endpoint::builder(iroh::endpoint::presets::Minimal)
            .secret_key(iroh::SecretKey::from_bytes(t.sekret(ktory)))
            .relay_mode(iroh::RelayMode::custom([przekaznik.clone()]))
            .clear_ip_transports()
            .bind()
            .await
            .expect("punkt");
        Self { punkt, t }
    }

    async fn zadzwon(&self, do_kogo: &Tozsamosc, tor: Tor, przekaznik: &iroh::RelayUrl) -> Connection {
        self.polacz(do_kogo, tor, przekaznik, ConnectOptions::new()).await
    }

    async fn polacz(&self, do_kogo: &Tozsamosc, tor: Tor, przekaznik: &iroh::RelayUrl, opcje: ConnectOptions) -> Connection {
        let (ktory, alpn) = if tor == Tor::Dom { (Punkt::Dom, ALPN_DOM) } else { (Punkt::Drzwi, ALPN_ZAPAS) };
        let id = iroh::EndpointId::from_bytes(do_kogo.punkt(ktory).bajty()).expect("klucz");
        let adres = iroh::EndpointAddr::new(id).with_relay_url(przekaznik.clone());
        let dzwonienie = self.punkt.connect_with_opts(adres, alpn, opcje).await.expect("adres");
        dzwonienie.await.expect("połączenie, jeszcze bez powitania")
    }

    fn powitanie(&self) -> Powitanie {
        Powitanie::nasze(&self.t, 1, Nr::losowy(), false, None, vec![])
    }
}

/// Wysyła list, nie patrząc na nic, i sprawdza, z jakim kodem zamknięto połączenie.
async fn natretnie(p: &Connection, powitanie: Option<&Powitanie>) -> u64 {
    if let Some(w) = powitanie {
        assert!(powitanie::dzwoniacy(p, w, S(5)).await.is_err(), "nikt nie powinien odpowiedzieć na to powitanie");
    }
    for _ in 0..20 {
        let Ok(Ok((s, _r))) = tokio::time::timeout(MS(500), p.open_bi()).await else { break };
        let _ = ramka::wyslij(&mut Zrywany::nowy(s), Some(ramka::LIST), Bytes::from_static(b"wpusc mnie"), 1000).await;
    }
    match tokio::time::timeout(S(12), p.closed()).await.expect("połączenie ma zostać zamknięte") {
        iroh::endpoint::ConnectionError::ApplicationClosed(c) => {
            assert!(c.reason.is_empty(), "odmowa nie tłumaczy, dlaczego");
            c.error_code.into_inner()
        }
        e => panic!("inne zamknięcie: {e}"),
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn obcy_nie_przechodzi_przez_dom() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let a = strona(&ta, petla(), std::slice::from_ref(&p.url), Czasy { powitanie: S(2), ..Czasy::default() }).await;
    a.siec.osoby(vec![znajomy(&tb, None)]).await;
    for tor in [Tor::Dom, Tor::Zapas] {
        let obcy = Spoza::nowy(Tozsamosc::losowa(), tor, &p.url).await;
        // Bez powitania, z własnym powitaniem i z powitaniem podszywającym się pod znajomego.
        let mut cudze = obcy.powitanie();
        (cudze.dom, cudze.drzwi) = (tb.podpisz_punkt(Punkt::Dom, wspolne::teraz_ms()), tb.podpisz_punkt(Punkt::Drzwi, wspolne::teraz_ms()));
        for w in [None, Some(obcy.powitanie()), Some(cudze)] {
            let kod = natretnie(&obcy.zadzwon(&ta, tor, &p.url).await, w.as_ref()).await;
            assert_eq!(kod, u64::from(ramka::KOD_ODMOWA));
        }
        obcy.punkt.close().await;
    }
    assert_eq!(a.skrzynka.ile(), 0);
    a.siec.zamknij().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wstrzymany_nie_trafia_do_odbiorcy() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let urle = [p.url.clone()];
    let a = strona(&ta, petla(), &urle, Czasy::default()).await;
    let b = strona(&tb, petla(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(15), "połączenie", || a.wprost(b.ja) && a.ma_zapas(b.ja)).await;
    assert!(b.list(a.ja, "przed").await);

    let mut wstrzymany = znajomy(&tb, Some(&p.url));
    wstrzymany.wstrzymany = true;
    a.siec.osoby(vec![wstrzymany]).await;
    let bylo = a.skrzynka.ile();
    az(S(5), "druga strona widzi zerwanie", || !b.osoba(a.ja).is_some_and(|o| o.polaczona())).await;
    for _ in 0..10 {
        assert!(!b.list(a.ja, "po wstrzymaniu").await);
        tokio::time::sleep(MS(400)).await;
    }
    assert_eq!(a.siec.list(b.ja, Bytes::from_static(b"x")).await, Err(BladSieci::PozaZasiegiem));
    assert_eq!((a.skrzynka.ile(), b.skrzynka.ile()), (bylo, 0));
    // Zerwanie i odmowa mają ten sam kod, co u kogoś zupełnie nieznanego.
    let spoza = Spoza::nowy(Tozsamosc::losowa(), Tor::Dom, &p.url).await;
    assert_eq!(natretnie(&spoza.zadzwon(&ta, Tor::Dom, &p.url).await, Some(&spoza.powitanie())).await, u64::from(ramka::KOD_ODMOWA));

    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    az(S(15), "wznowienie", || a.wprost(b.ja) && b.wprost(a.ja)).await;
    assert!(b.list(a.ja, "po wznowieniu").await);
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Kto zna kod, ten zna drzwi. Zapchane drzwi nie mogą odciąć znajomych od drogi wprost.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn tlok_pod_drzwiami_nie_blokuje_znajomych() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let urle = [p.url.clone()];
    let a = strona(&ta, petla(), &urle, Czasy { powitanie: S(30), ..Czasy::default() }).await;
    let natret = Spoza::nowy(Tozsamosc::losowa(), Tor::Zapas, &p.url).await;
    let mut milczace = vec![];
    for _ in 0..80 {
        let id = iroh::EndpointId::from_bytes(ta.punkt(Punkt::Drzwi).bajty()).expect("klucz");
        let adres = iroh::EndpointAddr::new(id).with_relay_url(p.url.clone());
        match natret.punkt.connect(adres, ALPN_ZAPAS).await {
            Ok(x) => milczace.push(x),
            Err(_) => break,
        }
    }
    assert!((32..80).contains(&milczace.len()), "drzwi mają granicę, a doszło {}", milczace.len());
    // Dzwoni tylko znajomy, więc jego połączenie musi zostać przyjęte.
    let znajomy_z_zewnatrz = Spoza::nowy(std::sync::Arc::into_inner(tb).expect("jedyny właściciel"), Tor::Dom, &p.url).await;
    a.siec.osoby(vec![znajomy(&znajomy_z_zewnatrz.t, None)]).await;
    let x = znajomy_z_zewnatrz.zadzwon(&ta, Tor::Dom, &p.url).await;
    powitanie::dzwoniacy(&x, &znajomy_z_zewnatrz.powitanie(), S(5)).await.expect("znajomy wchodzi mimo tłoku");
    a.siec.zamknij().await;
}

/// Obietnica dana w [`Siec::osoby`]. Listy lecą bez przerwy obiema stronami, część zapisów trwa, a wstrzymanie wpada
/// w losowym momencie. Od chwili powrotu licznik u odbiorcy ani drgnie.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn po_powrocie_z_osoby_nic_juz_nie_dochodzi() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let urle = [p.url.clone()];
    let a = strona(&ta, petla(), &urle, Czasy::default()).await;
    let b = strona(&tb, petla(), &urle, Czasy::default()).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    let mut wstrzymany = znajomy(&tb, Some(&p.url));
    wstrzymany.wstrzymany = true;
    a.skrzynka.twarda_praca.store(true, Relaxed);
    for runda in 0..12u64 {
        a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
        b.siec.obudz();
        az(S(15), "połączenie", || a.osoba(b.ja).is_some_and(|o| o.polaczona())).await;
        a.skrzynka.zapis_trwa_ms.store(if runda % 3 == 0 { 60_000 } else { runda % 4 }, Relaxed);
        let mut nadawcy = tokio::task::JoinSet::new();
        for i in 0..24usize {
            let (siec, ja) = (b.siec.clone(), a.ja);
            nadawcy.spawn(async move {
                // Co czwarty list jest duży, żeby wstrzymanie zastało go w połowie drogi.
                let tresc = Bytes::from(vec![7u8; if i % 4 == 0 { 1 << 20 } else { 200 }]);
                loop {
                    if siec.list(ja, tresc.clone()).await.is_err() {
                        tokio::time::sleep(MS(1)).await;
                    }
                }
            });
        }
        let przed = a.skrzynka.ile();
        az(S(10), "listy lecą", || a.skrzynka.ile() > przed + 5).await;
        tokio::time::sleep(Duration::from_micros(700 * runda)).await;
        let teraz = std::time::Instant::now();
        a.siec.osoby(vec![wstrzymany.clone()]).await;
        let bylo = a.skrzynka.ile();
        // Zapis trwa minutę. Na spokojnym komputerze wstrzymanie zajmuje kilka milisekund, na przeciążonym bywa sekunda.
        assert!(teraz.elapsed() < S(10), "wstrzymanie nie czeka, aż skończy się zapis");
        tokio::time::sleep(MS(150)).await;
        assert_eq!(a.skrzynka.ile(), bylo, "runda {runda}: list doszedł po powrocie z osoby()");
        nadawcy.shutdown().await;
    }
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Dzwoniący daje mało miejsca, dopóki nie wie, z kim rozmawia. Gdyby czekające listy zajęły je przed odpowiedzią na
/// powitanie, obie strony czekałyby na siebie do końca czasu na powitanie, a listy stałyby razem z nimi.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn listy_nie_wyprzedzaja_odpowiedzi_na_powitanie() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let a = strona(&ta, petla(), std::slice::from_ref(&p.url), Czasy::default()).await;
    let spoza = Spoza::nowy(std::sync::Arc::into_inner(tb).expect("jedyny właściciel"), Tor::Dom, &p.url).await;
    a.siec.osoby(vec![znajomy(&spoza.t, None)]).await;
    let mut nadawcy = tokio::task::JoinSet::new();
    for _ in 0..32 {
        let (siec, kto) = (a.siec.clone(), spoza.t.klucz());
        nadawcy.spawn(async move {
            loop {
                if siec.list(kto, Bytes::from(vec![7u8; 1 << 20])).await.is_err() {
                    tokio::time::sleep(MS(1)).await;
                }
            }
        });
    }
    // Na listy nikt tu nie odpowiada, więc wszystkie czekają na następne połączenie i rzucają się na nie naraz.
    let mut wczesniejsze = vec![];
    for uruchomienie in 1..=12 {
        let opcje = ConnectOptions::new().with_transport_config(transport::ustawienia(Pokretlo::nowe(Default::default())));
        let x = spoza.polacz(&ta, Tor::Dom, &p.url, opcje).await;
        let w = Powitanie { uruchomienie, ..spoza.powitanie() };
        let odpowiedz = powitanie::dzwoniacy(&x, &w, S(3)).await;
        assert!(odpowiedz.is_ok(), "połączenie {uruchomienie}: odpowiedź na powitanie utknęła za listami");
        wczesniejsze.push(x);
    }
    nadawcy.shutdown().await;
    a.siec.zamknij().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stary_podpisany_punkt_odrzucony() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let mut a = strona(&ta, petla(), std::slice::from_ref(&p.url), Czasy::default()).await;
    let klucz_b = tb.klucz();
    let spoza = Spoza::nowy(std::sync::Arc::into_inner(tb).expect("jedyny właściciel"), Tor::Dom, &p.url).await;
    // Znamy już punkt numer 2, a ta osoba pokazuje dobrze podpisany numer 1.
    let mut z = znajomy(&spoza.t, None);
    z.dom.wersja = 2;
    a.siec.osoby(vec![z.clone()]).await;
    let kod = natretnie(&spoza.zadzwon(&ta, Tor::Dom, &p.url).await, Some(&spoza.powitanie())).await;
    assert_eq!(kod, u64::from(ramka::KOD_ODMOWA));
    // Ten sam numer, ale inny punkt niż znany, też nie przechodzi.
    a.siec.osoby(vec![]).await;
    z.dom = wspolne::styki::PunktZnany { punkt: Klucz::losowy(), wersja: 1 };
    a.siec.osoby(vec![z.clone()]).await;
    assert_eq!(natretnie(&spoza.zadzwon(&ta, Tor::Dom, &p.url).await, Some(&spoza.powitanie())).await, u64::from(ramka::KOD_ODMOWA));
    assert_eq!(a.skrzynka.ile(), 0);
    // Nowszy niż znany przechodzi i jest zgłaszany do zapisania.
    a.siec.osoby(vec![]).await;
    z.dom.wersja = 0;
    a.siec.osoby(vec![z]).await;
    let polaczenie = spoza.zadzwon(&ta, Tor::Dom, &p.url).await;
    powitanie::dzwoniacy(&polaczenie, &spoza.powitanie(), S(5)).await.expect("nowszy punkt");
    let adres = a.zdarzenie(S(5), |z| matches!(z, ZdarzenieSieci::Adres { .. })).await;
    let Some(ZdarzenieSieci::Adres { kto, dom: Some(dom), drzwi: None, .. }) = adres else { panic!("{adres:?}") };
    assert_eq!((kto, dom.wersja, dom.punkt), (klucz_b, 1, spoza.t.punkt(Punkt::Dom)));
    a.siec.zamknij().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn restart_jednej_strony_wraca_w_kilka_sekund() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let l = Lacze::nowe(Opis::default());
    let urle = [p.url.clone()];
    let a = strona(&ta, l.a.clone(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    let b = strona(&tb, l.b.clone(), &urle, Czasy::default()).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(15), "połączenie", || a.wprost(b.ja) && b.wprost(a.ja)).await;
    // Program ginie bez pożegnania: nic już od niego nie wychodzi, więc druga strona nie wie, że go nie ma.
    l.tnij(true);
    p.tnij(true);
    tokio::time::sleep(MS(200)).await;
    let klucz_b = b.ja;
    b.siec.zamknij().await;
    drop(b);
    l.tnij(false);
    p.tnij(false);
    let b = strona(&tb, l.b.clone(), &urle, Czasy::default()).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    let ile = az(S(8), "list w obie strony po restarcie", || {
        let (x, y) = (a.osoba(klucz_b), b.osoba(a.ja));
        let (Some(x), Some(y)) = (x, y) else { return false };
        x.lacza(Tor::Dom).0.is_some() && x.lacza(Tor::Dom).0 == y.lacza(Tor::Dom).0
    })
    .await;
    assert!(a.list(klucz_b, "do nowego").await && b.list(a.ja, "od nowego").await);
    println!("po restarcie: {ile:?}");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn po_obudzeniu_dzwoni_od_razu() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let l = Lacze::nowe(Opis::default());
    let urle = [p.url.clone()];
    // Bez obudz() następna próba byłaby dopiero za minutę, a powrót internetu tu nie pomaga.
    let czasy = Czasy { bez_internetu: S(3600), dzwonienie: S(3), poza_od: S(60), szukanie: [(S(0), S(60)); 3], ..Czasy::default() };
    let a = strona(&ta, l.a.clone(), &urle, czasy.clone()).await;
    let b = strona(&tb, l.b.clone(), &urle, czasy).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(15), "połączenie", || a.wprost(b.ja)).await;
    // Długi sen: obie strony już wiedzą, że połączenia nie ma, i pierwsze próby się nie udały.
    l.tnij(true);
    p.tnij(true);
    az(S(15), "zerwanie", || !a.osoba(b.ja).is_some_and(|o| o.polaczona()) && !b.osoba(a.ja).is_some_and(|o| o.polaczona())).await;
    tokio::time::sleep(S(7)).await;
    l.tnij(false);
    p.tnij(false);
    tokio::time::sleep(S(3)).await;
    assert!(!a.osoba(b.ja).expect("osoba").polaczona(), "próba nic by nie pokazała, gdyby samo wróciło");
    a.siec.obudz();
    let ile = az(S(5), "połączenie po obudzeniu", || a.osoba(b.ja).is_some_and(|o| o.polaczona())).await;
    assert!(a.list(b.ja, "dzień dobry").await);
    println!("po obudzeniu: {ile:?}");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Krótki sen: połączenie wygląda na żywe, ale nikt już po drugiej stronie nie odpowiada.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn obudz_szybko_wykrywa_martwe_polaczenie() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let l = Lacze::nowe(Opis::default());
    let urle = [p.url.clone()];
    let mut a = strona(&ta, l.a.clone(), &urle, Czasy::default()).await;
    let b = strona(&tb, l.b.clone(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    a.zdarzenie(S(15), Strona::jest).await.expect("połączenie");
    a.siec.obudz();
    tokio::time::sleep(S(4)).await;
    assert!(a.osoba(b.ja).expect("osoba").polaczona(), "żywe połączenie przetrwa obudzenie");
    l.tnij(true);
    p.tnij(true);
    a.siec.obudz();
    let poza = |z: &ZdarzenieSieci| matches!(z, ZdarzenieSieci::Lacznosc { stan: StanLacza::Poza, .. });
    a.zdarzenie(S(4), poza).await.expect("martwe połączenie wykryte przed zwykłą ciszą");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Silnik i okna mają własne wątki, a te nie wiedzą nic o tokio.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wolania_ze_zwyklego_watku() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let urle = [p.url.clone()];
    let a = strona(&ta, petla(), &urle, Czasy::default()).await;
    let b = strona(&tb, petla(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(15), "połączenie", || a.wprost(b.ja)).await;
    let (siec, kto, port) = (a.siec.clone(), b.ja, a.siec.port());
    let watek = std::thread::spawn(move || {
        siec.obudz();
        siec.predkosc(kto, wspolne::styki::Predkosc::Pelna);
        siec.przyjmuj_nowych(true);
        siec.opis().len()
    });
    assert!(watek.join().expect("bez paniki") > 5);
    // Porzucenie też przychodzi z dowolnego wątku, a port wraca do systemu, choć ktoś był wstrzymany.
    a.siec.osoby(vec![]).await;
    a.siec.zamknij().await;
    std::thread::spawn(move || drop(a)).join().expect("bez paniki");
    az(S(5), "port wolny", || std::net::UdpSocket::bind(("127.0.0.1", port)).is_ok()).await;
    b.siec.zamknij().await;
}

/// Najpierw działa tylko przekaźnik, a droga wprost pojawia się później. Listy idą przez cały czas.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn przesiada_sie_na_droge_wprost_bez_zgubionego_listu() {
    let p = Przekaznik::nowy(MS(10)).await;
    let (ta, tb) = dwoje();
    let l = Lacze::nowe(Opis::default());
    l.tnij(true);
    let urle = [p.url.clone()];
    let a = strona(&ta, l.a.clone(), &urle, Czasy::default()).await;
    let b = strona(&tb, l.b.clone(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(15), "połączenie przez przekaźnik", || a.osoba(b.ja).is_some_and(|o| o.polaczona())).await;
    assert!(!a.wprost(b.ja));
    let nadawca = {
        let (siec, ja) = (a.siec.clone(), b.ja);
        tokio::spawn(async move {
            let mut nieudane = 0;
            for i in 0..100 {
                nieudane += u32::from(siec.list(ja, Bytes::from(format!("list {i}"))).await.is_err());
                tokio::time::sleep(MS(100)).await;
            }
            nieudane
        })
    };
    tokio::time::sleep(S(5)).await;
    l.tnij(false);
    let ile = az(S(12), "droga wprost", || a.wprost(b.ja) && b.wprost(a.ja)).await;
    println!("droga wprost po {ile:?}");
    assert_eq!(nadawca.await.expect("nadawca"), 0);
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

/// Wyłączenie VPN-u zwykle zrywa połączenia, więc wiadomość o nim nie może przepaść razem z nimi.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn o_przeszkodzie_wie_tez_druga_osoba() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let l = Lacze::nowe(Opis::default());
    let urle = [p.url.clone()];
    let mut a = strona(&ta, l.a.clone(), &urle, Czasy::default()).await;
    let mut b = strona(&tb, l.b.clone(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    let slyszy = |od, x| move |z: &ZdarzenieSieci| matches!(z, ZdarzenieSieci::Przeszkoda { kto, co } if *kto == od && *co == x);
    let vpn = Some(Przeszkoda::Vpn);
    b.wezel.ustaw_przeszkode(vpn);
    b.zdarzenie(S(1), slyszy(None, vpn)).await.expect("swój VPN");
    a.zdarzenie(S(15), slyszy(Some(b.ja), vpn)).await.expect("VPN po drugiej stronie");
    l.tnij(true);
    p.tnij(true);
    tokio::time::sleep(MS(200)).await;
    b.wezel.ustaw_przeszkode(None);
    az(S(15), "zerwanie", || !a.osoba(b.ja).is_some_and(|o| o.polaczona()) && !b.osoba(a.ja).is_some_and(|o| o.polaczona())).await;
    l.tnij(false);
    p.tnij(false);
    a.zdarzenie(S(20), slyszy(Some(b.ja), None)).await.expect("VPN po drugiej stronie wyłączony");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn wstrzymanie_zapomina_o_przeszkodzie() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let urle = [p.url.clone()];
    let mut a = strona(&ta, petla(), &urle, Czasy::default()).await;
    let b = strona(&tb, petla(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    let slyszy = |x| move |z: &ZdarzenieSieci| matches!(z, ZdarzenieSieci::Przeszkoda { kto: Some(k), co } if *k == b.ja && *co == x);
    b.wezel.ustaw_przeszkode(Some(Przeszkoda::Vpn));
    a.zdarzenie(S(15), slyszy(Some(Przeszkoda::Vpn))).await.expect("VPN po drugiej stronie");
    let mut wstrzymany = znajomy(&tb, Some(&p.url));
    wstrzymany.wstrzymany = true;
    a.siec.osoby(vec![wstrzymany]).await;
    a.zdarzenie(S(5), slyszy(None)).await.expect("po wstrzymaniu nic już nie wiemy o tamtym VPN");
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn opis_nie_ma_adresow_ip() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let urle = [p.url.clone()];
    let a = strona(&ta, petla(), &urle, Czasy::default()).await;
    let b = strona(&tb, petla(), &urle, Czasy::default()).await;
    a.siec.osoby(vec![znajomy(&tb, Some(&p.url))]).await;
    b.siec.osoby(vec![znajomy(&ta, Some(&p.url))]).await;
    az(S(15), "połączenie wprost", || a.wprost(b.ja)).await;
    // Zmiana adresu też ma być opisana samym słowem.
    let raport = |ip: [u8; 4], port| {
        let mut r = a.wezel.punkty.dom.net_report().get().unwrap_or_default();
        r.global_v4 = Some(std::net::SocketAddrV4::new(ip.into(), port));
        r
    };
    a.wezel.zmiany.zapisz(&raport([203, 0, 113, 7], 4444));
    assert!(a.wezel.zmiany.zapisz(&raport([203, 0, 113, 8], 4445)));
    let opis = a.siec.opis();
    assert!(opis.iter().any(|x| x.starts_with("Osoba ") && x.contains("wprost")), "{opis:?}");
    assert!(opis.iter().any(|x| x.contains("Nasz adres w internecie: zmienił się")), "{opis:?}");
    for linia in &opis {
        for slowo in linia.split(|c: char| !(c.is_ascii_hexdigit() || c == '.' || c == ':')) {
            let slowo = slowo.trim_matches(['.', ':']);
            assert!(slowo.parse::<std::net::IpAddr>().is_err(), "adres w opisie: {linia}");
            assert!(slowo.parse::<std::net::SocketAddr>().is_err(), "adres w opisie: {linia}");
        }
    }
    tokio::join!(a.siec.zamknij(), b.siec.zamknij());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn zajety_port_jest_zastepowany_a_gniazda_zostaja_na_petli() {
    let p = Przekaznik::nowy(MS(1)).await;
    let (ta, tb) = dwoje();
    let urle = [p.url.clone()];
    let a = strona(&ta, petla(), &urle, Czasy::default()).await;
    let port = a.siec.port();
    let b = strona(&tb, crate::punkty::Gniazda::Port { port: Some(port), petla: true }, &urle, Czasy::default()).await;
    assert!(port != 0 && b.siec.port() != 0 && b.siec.port() != port);
    for x in [&a, &b] {
        let gniazda = x.wezel.punkty.dom.bound_sockets();
        assert_eq!(gniazda.len(), 2);
        assert!(gniazda.iter().all(|g| g.ip().is_loopback() && g.port() == x.siec.port()), "{gniazda:?}");
        assert!(x.wezel.punkty.drzwi.bound_sockets().is_empty(), "drzwi nie mają żadnego gniazda");
    }
    a.siec.zamknij().await;
    drop(a);
    let c = strona(&ta, crate::punkty::Gniazda::Port { port: Some(port), petla: true }, &urle, Czasy::default()).await;
    assert_eq!(c.siec.port(), port, "wolny port jest brany dokładnie taki, o jaki proszono");
    assert!(!c.siec.otworz_port().await, "na pętli nie ma routera, którego można prosić");
    tokio::join!(b.siec.zamknij(), c.siec.zamknij());
}
