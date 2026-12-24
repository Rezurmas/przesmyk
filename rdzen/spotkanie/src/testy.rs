//! Próby spotkania na prawdziwym iroh i prawdziwym przekaźniku, wszystko na tym jednym komputerze.
//! Kod liczy się tu szybko i byle jak, żeby nie czekać sekundy na każdy klucz.

use std::{
    net::Ipv4Addr,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use iroh::{
    Endpoint, RelayMode, RelayUrl, SecretKey,
    endpoint::{Connection, NetReportConfig, PortmapperConfig, presets},
};
use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use tokio::{sync::mpsc, time::timeout};
use vodozemac::sas::Sas;
use wspolne::{
    DOBA_MS, Klucz, Nr,
    kod::{Kod, Zaproszenie},
    okno::PowodKonca,
    protokol::{ALPN_DRZWI, PROTOKOL},
    styki::{Cel, DecyzjaSpotkania as D, NowyZnajomy, Spotkanie, ZdarzenieSpotkania as Z},
    teraz_ms,
    tozsamosc::{Punkt, Tozsamosc},
};

use crate::{
    Drzwi, Granice, Katalog, KatalogPamiec, KonfigDrzwi,
    liczydlo::Liczydlo,
    uzgodnienie::{Rola, Wspolne, zobowiazanie},
    wiadomosci::{Czytnik, Pisak, Tor, Wiadomosc},
    wizytowka,
};

fn szybki(k: &Klucz) -> Kod {
    let n = u32::from_le_bytes(k.bajty()[..4].try_into().unwrap()) % 10_000;
    Kod::czytaj(&format!("Nocna Wydra {n:04}")).unwrap()
}

async fn przekaznik() -> (Server, RelayUrl) {
    let mut c = ServerConfig::default();
    c.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
    let s = Server::spawn(c).await.unwrap();
    let u = format!("http://{}", s.http_addr().unwrap()).parse().unwrap();
    (s, u)
}

async fn punkt(t: &Tozsamosc, przy: &RelayUrl) -> Endpoint {
    let mut raport = NetReportConfig::default();
    raport.captive_portal_check = false;
    let b = Endpoint::builder(presets::Minimal).secret_key(SecretKey::from_bytes(t.sekret(Punkt::Drzwi)));
    let b = b.alpns(vec![ALPN_DRZWI.to_vec()]).relay_mode(RelayMode::custom([przy.clone()]));
    let p = b.portmapper_config(PortmapperConfig::Disabled).net_report_config(raport).clear_ip_transports().bind().await.unwrap();
    p.online().await;
    p
}

struct Komputer {
    t: Arc<Tozsamosc>,
    d: Arc<Drzwi>,
    punkt: Endpoint,
    pukania: mpsc::Receiver<Spotkanie>,
}

struct Swiat {
    _serwery: Vec<Server>,
    przekazniki: Vec<RelayUrl>,
    katalog: KatalogPamiec,
    granice: Granice,
}

const PUKANIE: Duration = Duration::from_millis(900);

impl Swiat {
    async fn nowy(przekaznikow: usize) -> Self {
        let (mut serwery, mut adresy) = (vec![], vec![]);
        for _ in 0..przekaznikow {
            let (s, u) = przekaznik().await;
            serwery.push(s);
            adresy.push(u);
        }
        let granice = Granice { pukanie: PUKANIE, porownanie: Duration::from_secs(20), ..Default::default() };
        Self { _serwery: serwery, przekazniki: adresy, katalog: KatalogPamiec::default(), granice }
    }

    async fn komputer(&self) -> Komputer {
        self.komputer_przy(0, Tozsamosc::losowa()).await
    }

    async fn komputer_przy(&self, ktory: usize, t: Tozsamosc) -> Komputer {
        let t = Arc::new(t);
        let punkt = punkt(&t, &self.przekazniki[ktory]).await;
        let k = KonfigDrzwi {
            punkt: punkt.clone(),
            tozsamosc: t.clone(),
            kod: szybki(&t.klucz()),
            katalog: Arc::new(self.katalog.clone()),
            przekazniki: self.przekazniki.clone(),
            granice: self.granice.clone(),
        };
        let (d, pukania) = Drzwi::z_liczydlem(k, Liczydlo::udawane(szybki));
        let (d2, p2) = (d.clone(), punkt.clone());
        tokio::spawn(async move {
            while let Some(c) = p2.accept().await {
                let d = d2.clone();
                tokio::spawn(async move {
                    if let Ok(p) = c.await {
                        d.obsluz(p).await;
                    }
                });
            }
        });
        let kod = szybki(&t.klucz());
        while self.katalog.znajdz(kod.miejsce_spotkania()).await.is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        Komputer { t, d, punkt, pukania }
    }
}

impl Komputer {
    fn kod(&self) -> Kod {
        szybki(&self.t.klucz())
    }
    fn zaproszenie(&self) -> Cel {
        Cel::Zaproszenie(Zaproszenie { klucz: self.t.klucz(), drzwi: self.t.punkt(Punkt::Drzwi) })
    }
    async fn karta(&mut self) -> Spotkanie {
        timeout(Duration::from_secs(10), self.pukania.recv()).await.expect("nikt nie zapukał").unwrap()
    }
}

async fn dalej(s: &mut Spotkanie) -> Z {
    timeout(Duration::from_secs(25), s.zdarzenia.recv()).await.expect("cisza zamiast zdarzenia").expect("brak ostatniego słowa")
}

async fn do_slow(s: &mut Spotkanie) -> (String, [String; 3]) {
    loop {
        match dalej(s).await {
            Z::Porownajcie { wspolny, slowa } => return (wspolny, slowa),
            Z::Kto { .. } | Z::Puka => {}
            z => panic!("{z:?}"),
        }
    }
}

async fn wynik(s: &mut Spotkanie) -> Result<NowyZnajomy, PowodKonca> {
    loop {
        match dalej(s).await {
            Z::Gotowe(n) => return Ok(*n),
            Z::Koniec(p) => return Err(p),
            _ => {}
        }
    }
}

fn zgodni(a: &Komputer, b: &Komputer, wa: Result<NowyZnajomy, PowodKonca>, wb: Result<NowyZnajomy, PowodKonca>, przy: &Swiat) {
    for (n, kto) in [(wa.unwrap(), b), (wb.unwrap(), a)] {
        assert_eq!((n.klucz, n.kod), (kto.t.klucz(), kto.kod()));
        assert_eq!((n.dom.punkt, n.drzwi.punkt), (kto.t.punkt(Punkt::Dom), kto.t.punkt(Punkt::Drzwi)));
        assert!(przy.przekazniki.iter().any(|u| Some(u.to_string()) == n.przekaznik), "{:?}", n.przekaznik);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn oboje_widza_te_same_slowa() {
    let s = Swiat::nowy(2).await;
    // Czekają przy różnych przekaźnikach, a wizytówka nie mówi, przy którym
    let (a, mut b) = (s.komputer_przy(0, Tozsamosc::losowa()).await, s.komputer_przy(1, Tozsamosc::losowa()).await);
    for cel in [Cel::Kod(b.kod()), b.zaproszenie()] {
        let mut u_a = a.d.zapukaj(cel);
        assert_eq!(dalej(&mut u_a).await, Z::Kto { klucz: b.t.klucz(), kod: b.kod() });
        assert_eq!(dalej(&mut u_a).await, Z::Puka);
        let mut u_b = b.karta().await;
        assert_eq!(dalej(&mut u_b).await, Z::Kto { klucz: a.t.klucz(), kod: a.kod() });
        u_b.decyzje.send(D::Otworz).await.unwrap();
        let (slowa_a, slowa_b) = (do_slow(&mut u_a).await, do_slow(&mut u_b).await);
        assert_eq!(slowa_a, slowa_b);
        assert_eq!(slowa_a.0.len(), 64);
        u_a.decyzje.send(D::Zgadza).await.unwrap();
        assert_eq!(dalej(&mut u_b).await, Z::DrugaStronaPotwierdzila);
        u_b.decyzje.send(D::Zgadza).await.unwrap();
        let (wa, wb) = tokio::join!(wynik(&mut u_a), wynik(&mut u_b));
        zgodni(&a, &b, wa, wb, &s);
        assert!(u_a.zdarzenia.recv().await.is_none() && u_b.zdarzenia.recv().await.is_none(), "po ostatnim słowie nic już nie ma");
    }
}

/// Ktoś w środku prowadzi dwie rozmowy, każdą z własnym kluczem. Dalej nie może zrobić nic, czego by nie zdradziły słowa.
#[tokio::test(flavor = "multi_thread")]
async fn podsluch_w_srodku_daje_inne_slowa() {
    let s = Swiat::nowy(1).await;
    let (a, mut b) = (s.komputer().await, s.komputer().await);
    let mut srodek = s.komputer().await;
    let mut u_a = a.d.zapukaj(Cel::Kod(srodek.kod()));
    let mut s1 = srodek.karta().await;
    let mut s2 = srodek.d.zapukaj(Cel::Kod(b.kod()));
    let mut u_b = b.karta().await;
    s1.decyzje.send(D::Otworz).await.unwrap();
    u_b.decyzje.send(D::Otworz).await.unwrap();
    let (x, y) = (do_slow(&mut u_a).await, do_slow(&mut u_b).await);
    assert!(x.0 != y.0 && x.1 != y.1, "{x:?} {y:?}");
    assert_eq!((x, y), (do_slow(&mut s1).await, do_slow(&mut s2).await));
    // I od początku nie jest tym, za kogo miałby się podawać
    u_a.decyzje.send(D::RozniSie).await.unwrap();
    assert_eq!(wynik(&mut u_a).await, Err(PowodKonca::Rozne));
    assert_eq!(wynik(&mut s1).await, Err(PowodKonca::Rozne));
}

/// Pukanie zrobione ręcznie, żeby druga strona mogła kłamać.
async fn recznie(kto: &Tozsamosc, p: &Endpoint, do_kogo: &Komputer) -> (Connection, Pisak, Czytnik, Nr, Vec<u8>) {
    let c = p.connect(do_kogo.punkt.addr(), ALPN_DRZWI).await.unwrap();
    let (w, r) = c.open_bi().await.unwrap();
    let (mut w, nr) = (Pisak(w), Nr::losowy());
    let drzwi = kto.podpisz_punkt(Punkt::Drzwi, teraz_ms());
    let pukam = w.pisz(&Wiadomosc::Pukam { wersja: PROTOKOL, nr, drzwi }).await.unwrap();
    (c, w, Czytnik::nowy(r), nr, pukam)
}

/// Pukany, który pokazuje inny klucz, niż zapowiedział: tak szukałby słów pasujących do drugiej rozmowy.
#[tokio::test(flavor = "multi_thread")]
async fn zobowiazanie_nie_da_sie_zmienic_po_czasie() {
    let s = Swiat::nowy(1).await;
    let a = s.komputer().await;
    let zly = Arc::new(Tozsamosc::losowa());
    let p = punkt(&zly, &s.przekazniki[0]).await;
    for uczciwy in [true, false] {
        let cel = Zaproszenie { klucz: zly.klucz(), drzwi: zly.punkt(Punkt::Drzwi) };
        let mut u_a = a.d.zapukaj(Cel::Zaproszenie(cel));
        let c = p.accept().await.unwrap().await.unwrap();
        let (w, r) = c.accept_bi().await.unwrap();
        let (mut w, mut r) = (Pisak(w), Czytnik::nowy(r));
        let (_, pukam) = r.czytaj().await.unwrap();
        let (zapowiedziany, pokazany) = (Sas::new().public_key(), Sas::new().public_key());
        let z = zobowiazanie(if uczciwy { &pokazany } else { &zapowiedziany }, &pukam);
        w.pisz(&Wiadomosc::Otwieram { drzwi: zly.podpisz_punkt(Punkt::Drzwi, teraz_ms()), zobowiazanie: z }).await.unwrap();
        assert!(matches!(r.czytaj().await.unwrap().0, Wiadomosc::Klucz { .. }));
        w.pisz(&Wiadomosc::Klucz { sas: pokazany.to_base64() }).await.unwrap();
        if uczciwy {
            do_slow(&mut u_a).await;
        } else {
            assert_eq!(wynik(&mut u_a).await, Err(PowodKonca::Rozne), "słów w ogóle nie wolno pokazać");
        }
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn zgoda_jednej_strony_niczego_nie_zapisuje() {
    let s = Swiat::nowy(1).await;
    let (a, b) = (s.komputer().await, s.komputer().await);
    // Druga strona jest zrobiona ręcznie: sama potwierdza i patrzy, czy dostanie punkt „dom” bez zgody człowieka
    let obcy = Tozsamosc::losowa();
    let p = punkt(&obcy, &s.przekazniki[0]).await;
    let mut b = b;
    let (c, mut w, mut r, _, _) = recznie(&obcy, &p, &b).await;
    let mut u_b = b.karta().await;
    u_b.decyzje.send(D::Otworz).await.unwrap();
    assert!(matches!(r.czytaj().await.unwrap().0, Wiadomosc::Otwieram { .. }));
    w.pisz(&Wiadomosc::Klucz { sas: Sas::new().public_key().to_base64() }).await.unwrap();
    assert!(matches!(r.czytaj().await.unwrap().0, Wiadomosc::Klucz { .. }));
    w.pisz(&Wiadomosc::Zgadza).await.unwrap();
    do_slow(&mut u_b).await;
    assert_eq!(dalej(&mut u_b).await, Z::DrugaStronaPotwierdzila);
    let cisza = timeout(Duration::from_millis(500), r.czytaj()).await;
    assert!(cisza.is_err(), "bez kliknięcia nic nie wychodzi: {:?}", cisza.map(|x| x.map(|y| y.0)));
    c.close(0u32.into(), b"");
    assert_eq!(wynik(&mut u_b).await, Err(PowodKonca::Zerwane));

    // I to samo między dwoma prawdziwymi: jedna strona zgadza się, druga widzi różnicę
    let mut u_a = a.d.zapukaj(Cel::Kod(b.kod()));
    let mut u_b = b.karta().await;
    u_b.decyzje.send(D::Otworz).await.unwrap();
    do_slow(&mut u_a).await;
    u_a.decyzje.send(D::Zgadza).await.unwrap();
    do_slow(&mut u_b).await;
    u_b.decyzje.send(D::RozniSie).await.unwrap();
    let (wa, wb) = tokio::join!(wynik(&mut u_a), wynik(&mut u_b));
    assert_eq!((wa, wb), (Err(PowodKonca::Rozne), Err(PowodKonca::Rozne)));
}

#[tokio::test(flavor = "multi_thread")]
async fn pukanie_naraz_zostaje_jednym() {
    let s = Swiat::nowy(1).await;
    let mut kart = 0;
    for i in 0..12 {
        let (mut a, mut b) = (s.komputer().await, s.komputer().await);
        let mut u_a = a.d.zapukaj(Cel::Kod(b.kod()));
        // Raz naprawdę naraz, raz z różnym opóźnieniem, a na koniec dopiero, gdy karta już czeka
        tokio::time::sleep(Duration::from_millis([0, 0, 1, 3, 8, 20][i % 6])).await;
        let zdazyla = if i == 11 { Some(b.karta().await) } else { None };
        let mut u_b = b.d.zapukaj(if i % 2 == 0 { a.zaproszenie() } else { Cel::Kod(a.kod()) });
        // Nikt nie klika „Otwórz”, bo oboje sami o to poprosili
        let (x, y) = tokio::join!(do_slow(&mut u_a), do_slow(&mut u_b));
        assert_eq!(x, y, "runda {i}");
        if i == 0 || i == 11 {
            // Ludzie porównują długo, a przejęte połączenie nie może paść razem z czasem pukania
            tokio::time::sleep(PUKANIE * 2 + Duration::from_millis(300)).await;
        }
        u_a.decyzje.send(D::Zgadza).await.unwrap();
        u_b.decyzje.send(D::Zgadza).await.unwrap();
        let (wa, wb) = tokio::join!(wynik(&mut u_a), wynik(&mut u_b));
        zgodni(&a, &b, wa, wb, &s);
        // Karta mogła mignąć, ale zawsze sama znika
        for mut k in zdazyla.into_iter().chain(a.pukania.try_recv().ok()).chain(b.pukania.try_recv().ok()) {
            kart += 1;
            assert_eq!(wynik(&mut k).await, Err(PowodKonca::Cisza));
        }
    }
    assert!(kart >= 1);
}

/// Uciszone pukanie leży jeszcze chwilę bez odpowiedzi. Gdy właściciel sam zapuka do tej osoby, mają się spotkać, a nie minąć.
#[tokio::test(flavor = "multi_thread")]
async fn uciszone_pukanie_przydaje_sie_do_wlasnego() {
    let s = Swiat::nowy(1).await;
    for (mniejszy, wylaczone) in [(true, true), (true, false), (false, true), (false, false)] {
        let (mut a, mut b) = (s.komputer().await, s.komputer().await);
        if (a.t.klucz().bajty() < b.t.klucz().bajty()) != mniejszy {
            std::mem::swap(&mut a, &mut b);
        }
        b.d.przyjmuj_nowych(!wylaczone);
        let mut u_a = a.d.zapukaj(Cel::Kod(b.kod()));
        while dalej(&mut u_a).await != Z::Puka {}
        if !wylaczone {
            let mut k = b.karta().await;
            k.decyzje.send(D::NieTeraz).await.unwrap();
            assert_eq!(wynik(&mut k).await, Err(PowodKonca::Cisza));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let mut u_b = b.d.zapukaj(Cel::Kod(a.kod()));
        let (x, y) = tokio::join!(do_slow(&mut u_a), do_slow(&mut u_b));
        assert_eq!(x, y, "mniejszy klucz: {mniejszy}, wyłączone: {wylaczone}");
        u_a.decyzje.send(D::Zgadza).await.unwrap();
        u_b.decyzje.send(D::Zgadza).await.unwrap();
        let (wa, wb) = tokio::join!(wynik(&mut u_a), wynik(&mut u_b));
        zgodni(&a, &b, wa, wb, &s);
    }
}

/// Mierzy, co i po jakim czasie widzi pukający.
async fn z_zewnatrz(a: &Komputer, cel: Cel) -> (PowodKonca, Duration) {
    let mut u = a.d.zapukaj(cel);
    assert!(matches!(dalej(&mut u).await, Z::Kto { .. }));
    assert_eq!(dalej(&mut u).await, Z::Puka);
    let t = Instant::now();
    (wynik(&mut u).await.unwrap_err(), t.elapsed())
}

/// Czasy ciszy, jakie widzi pukający: po odmowie, bez reakcji, przy wyłączonym przyjmowaniu i po wyczerpaniu limitu.
async fn czasy_ciszy() -> Vec<u128> {
    let mut s = Swiat::nowy(1).await;
    s.granice.lacznie = (2, Duration::from_secs(3600));
    let mut b = s.komputer().await;
    let mut wyniki = vec![];
    for co in ["nie teraz", "nic", "wyłączone", "limit"] {
        let a = s.komputer().await;
        b.d.przyjmuj_nowych(co != "wyłączone");
        let cel = Cel::Kod(b.kod());
        let reszta = async {
            match co {
                "nie teraz" => {
                    let mut k = b.karta().await;
                    k.decyzje.send(D::NieTeraz).await.unwrap();
                    assert_eq!(wynik(&mut k).await, Err(PowodKonca::Cisza));
                }
                "nic" => assert_eq!(wynik(&mut b.karta().await).await, Err(PowodKonca::Cisza)),
                _ => assert!(timeout(PUKANIE, b.pukania.recv()).await.is_err(), "{co}: karta nie może się pokazać"),
            }
        };
        let (w, ()) = tokio::join!(z_zewnatrz(&a, cel), reszta);
        wyniki.push((co, w));
    }
    let czasy: Vec<_> = wyniki.iter().map(|(_, (_, t))| t.as_millis()).collect();
    println!("czasy ciszy {czasy:?} ms");
    assert!(wyniki.iter().all(|(_, (p, _))| *p == PowodKonca::Cisza), "{wyniki:?}");
    czasy
}

/// Zajęty komputer potrafi spóźnić jeden pomiar, a prawdziwa różnica wyszłaby za każdym razem.
#[tokio::test(flavor = "multi_thread")]
async fn odmowa_cisza_i_wylaczone_wygladaja_tak_samo() {
    let mut wszystkie = vec![];
    for _ in 0..3 {
        let czasy = czasy_ciszy().await;
        if czasy.iter().max().unwrap() - czasy.iter().min().unwrap() < 60 {
            return;
        }
        wszystkie.push(czasy);
    }
    panic!("{wszystkie:?}");
}

#[tokio::test(flavor = "multi_thread")]
async fn czwarta_proba_w_10_minut_odrzucona() {
    let mut s = Swiat::nowy(1).await;
    s.granice.pukanie = Duration::from_millis(150);
    let (a, mut b) = (s.komputer().await, s.komputer().await);
    for i in 0..5 {
        // Kod i zaproszenie to ta sama osoba
        let mut u = a.d.zapukaj(if i % 2 == 0 { Cel::Kod(b.kod()) } else { b.zaproszenie() });
        assert_eq!(wynik(&mut u).await, Err(if i < 3 { PowodKonca::Cisza } else { PowodKonca::Limit }), "próba {i}");
    }
    // Zmieniony program nie pilnuje się sam, więc pilnujemy go my: czwarta karta już się nie pokazuje
    while b.pukania.try_recv().is_ok() {}
    let obcy = Tozsamosc::losowa();
    let p = punkt(&obcy, &s.przekazniki[0]).await;
    for i in 0..4 {
        let c = recznie(&obcy, &p, &b).await.0;
        let karta = timeout(Duration::from_millis(400), b.pukania.recv()).await.is_ok();
        assert_eq!(karta, i < 3, "próba {i}");
        c.close(0u32.into(), b"");
    }
}

static LICZONE: AtomicU32 = AtomicU32::new(0);
fn liczony(k: &Klucz) -> Kod {
    LICZONE.fetch_add(1, Relaxed);
    szybki(k)
}

#[tokio::test(flavor = "multi_thread")]
async fn dwudzieste_pierwsze_w_godzine_odrzucone() {
    let s = Swiat::nowy(1).await;
    let t = Arc::new(Tozsamosc::losowa());
    let p = punkt(&t, &s.przekazniki[0]).await;
    let k = KonfigDrzwi {
        punkt: p.clone(),
        tozsamosc: t.clone(),
        kod: szybki(&t.klucz()),
        katalog: Arc::new(s.katalog.clone()),
        przekazniki: s.przekazniki.clone(),
        granice: Granice { pukanie: Duration::from_secs(20), ..Default::default() },
    };
    let (d, mut pukania) = Drzwi::z_liczydlem(k, Liczydlo::udawane(liczony));
    let (d2, p2) = (d.clone(), p.clone());
    tokio::spawn(async move {
        while let Some(c) = p2.accept().await {
            let d = d2.clone();
            tokio::spawn(async move { d.obsluz(c.await.unwrap()).await });
        }
    });
    let (mut trzymane, mut karty) = (vec![], 0);
    for i in 0..24 {
        // Za każdym razem ktoś inny, więc limit na osobę tu nie pomaga
        let obcy = Tozsamosc::losowa();
        let kto = punkt(&obcy, &s.przekazniki[0]).await;
        let c = kto.connect(p.addr(), ALPN_DRZWI).await.unwrap();
        let (w, r) = c.open_bi().await.unwrap();
        let drzwi = obcy.podpisz_punkt(Punkt::Drzwi, teraz_ms());
        Pisak(w).pisz(&Wiadomosc::Pukam { wersja: PROTOKOL, nr: Nr::losowy(), drzwi }).await.unwrap();
        let k = timeout(Duration::from_millis(if i < 20 { 3000 } else { 200 }), pukania.recv()).await;
        karty += u32::from(k.is_ok());
        trzymane.push((kto, c, r, k));
    }
    assert_eq!((karty, LICZONE.load(Relaxed)), (20, 20), "nad limitem nie wolno nawet liczyć kodu");
}

#[tokio::test(flavor = "multi_thread")]
async fn pukanie_znika_po_minucie() {
    assert_eq!(Granice::default().pukanie, Duration::from_secs(60));
    let s = Swiat::nowy(1).await;
    let (a, mut b) = (s.komputer().await, s.komputer().await);
    let mut u_a = a.d.zapukaj(Cel::Kod(b.kod()));
    let (mut k, t) = (b.karta().await, Instant::now());
    let (wa, wb) = tokio::join!(wynik(&mut u_a), async { (wynik(&mut k).await, t.elapsed()) });
    assert_eq!((wa, wb.0), (Err(PowodKonca::Cisza), Err(PowodKonca::Cisza)));
    assert!(wb.1 > PUKANIE - Duration::from_millis(200) && wb.1 < PUKANIE + Duration::from_millis(200), "{:?}", wb.1);
    assert!(k.decyzje.send(D::Otworz).await.is_err() || k.zdarzenia.recv().await.is_none(), "po czasie nie da się otworzyć");
    // Odejście pukającego też zabiera kartę, i to od razu
    let u_a = a.d.zapukaj(Cel::Kod(b.kod()));
    let (mut k, t) = (b.karta().await, Instant::now());
    drop(u_a);
    assert_eq!(wynik(&mut k).await, Err(PowodKonca::Cisza));
    assert!(t.elapsed() < Duration::from_millis(600), "{:?}", t.elapsed());
}

fn kto_ma_kod(kod: Kod, l: &[Tozsamosc]) -> bool {
    l.iter().any(|t| szybki(&t.klucz()) == kod)
}

#[tokio::test(flavor = "multi_thread")]
async fn cudza_wizytowka_pod_moim_kodem_odrzucona() {
    let s = Swiat::nowy(1).await;
    let (a, b) = (s.komputer().await, s.komputer().await);
    let miejsce = b.kod().miejsce_spotkania();
    let prawdziwa = s.katalog.znajdz(miejsce).await.remove(0);
    let zly = Tozsamosc::losowa();
    let cudza = wizytowka::wypisz(&zly, teraz_ms() + 1000);
    // Klucz prawdziwy, ale drzwi cudze: podpis się nie zgadza
    let mut podmieniona = prawdziwa.clone();
    podmieniona[33..65].copy_from_slice(zly.punkt(Punkt::Drzwi).bajty());
    s.katalog.0.lock().unwrap().insert(miejsce, vec![cudza.clone(), podmieniona.clone(), vec![], vec![1; 4000], prawdziwa]);
    let mut u = a.d.zapukaj(Cel::Kod(b.kod()));
    assert_eq!(dalej(&mut u).await, Z::Kto { klucz: b.t.klucz(), kod: b.kod() });
    s.katalog.0.lock().unwrap().insert(miejsce, vec![cudza, podmieniona]);
    let mut u = a.d.zapukaj(Cel::Kod(b.kod()));
    assert_eq!(dalej(&mut u).await, Z::Koniec(PowodKonca::Niema));
    // Własny kod i własne zaproszenie to też nikt
    for cel in [Cel::Kod(a.kod()), a.zaproszenie()] {
        assert_eq!(wynik(&mut a.d.zapukaj(cel)).await, Err(PowodKonca::Niema));
    }
}

#[tokio::test]
async fn z_kilku_wizytowek_najswiezsza() {
    let (t, l) = (Tozsamosc::losowa(), Liczydlo::udawane(szybki));
    let teraz = teraz_ms();
    let w = |kiedy: i64| wizytowka::wypisz(&t, teraz + kiedy);
    let wybor = |lista: Vec<Vec<u8>>| {
        let (l, kod) = (&l, szybki(&t.klucz()));
        async move { wizytowka::wybierz(&lista, kod, l, teraz).await.map(|w| w.czas - teraz) }
    };
    assert_eq!(wybor(vec![w(-5000), w(-10), w(-90_000)]).await, Some(-10));
    assert_eq!(wybor(vec![w(DOBA_MS + 60_000), w(-10)]).await, Some(-10), "z przyszłości nie wolno wygrać");
    assert_eq!(wybor(vec![]).await, None);
}

static SMIECI: AtomicU32 = AtomicU32::new(0);

#[tokio::test]
async fn smieci_w_katalogu_nie_licza_kodu_w_nieskonczonosc() {
    fn licz(k: &Klucz) -> Kod {
        SMIECI.fetch_add(1, Relaxed);
        szybki(k)
    }
    let osoby: Vec<_> = (0..200).map(|_| Tozsamosc::losowa()).collect();
    let kod = (0..10_000).map(|n| Kod::czytaj(&format!("Nocna Wydra {n:04}")).unwrap()).find(|k| !kto_ma_kod(*k, &osoby)).unwrap();
    let mut smieci: Vec<_> = osoby.iter().map(|t| wizytowka::wypisz(t, teraz_ms())).collect();
    smieci.extend((0..200u8).map(|i| vec![i; wizytowka::DLUGOSC]));
    let w = wizytowka::wybierz(&smieci, kod, &Liczydlo::udawane(licz), teraz_ms()).await;
    assert_eq!((w, SMIECI.load(Relaxed)), (None, 5));
}

#[tokio::test(flavor = "multi_thread")]
async fn wizytowka_bez_adresu_ip() {
    let s = Swiat::nowy(1).await;
    let a = s.komputer().await;
    let w = s.katalog.znajdz(a.kod().miejsce_spotkania()).await.remove(0);
    // Cała treść jest znana co do bajta: wersja, dwa klucze, czas i podpis. Na nic innego nie ma miejsca.
    assert_eq!(w.len(), 1 + 32 + 32 + 8 + 64);
    assert_eq!((w[0], &w[1..33], &w[33..65]), (1, &a.t.klucz().bajty()[..], &a.t.punkt(Punkt::Drzwi).bajty()[..]));
    let czas = i64::from_le_bytes(w[65..73].try_into().unwrap());
    assert!((teraz_ms() - czas).abs() < 60_000);
}

#[tokio::test(flavor = "multi_thread")]
async fn zerwane_w_trakcie_konczy_po_obu_stronach() {
    let s = Swiat::nowy(1).await;
    let (a, mut b) = (s.komputer().await, s.komputer().await);
    // Okno zamknięte przed otwarciem, w trakcie porównywania i już po własnej zgodzie
    for (i, kto) in ["a", "b", "a po zgodzie"].iter().enumerate() {
        let mut u_a = a.d.zapukaj(Cel::Kod(b.kod()));
        let mut u_b = b.karta().await;
        u_b.decyzje.send(D::Otworz).await.unwrap();
        do_slow(&mut u_a).await;
        do_slow(&mut u_b).await;
        if i == 2 {
            u_a.decyzje.send(D::Zgadza).await.unwrap();
            assert_eq!(dalej(&mut u_b).await, Z::DrugaStronaPotwierdzila);
        }
        let mut zostaje = if *kto == "b" {
            drop(u_b);
            u_a
        } else {
            drop(u_a);
            u_b
        };
        let t = Instant::now();
        assert_eq!(wynik(&mut zostaje).await, Err(PowodKonca::Zerwane), "{kto}");
        assert!(t.elapsed() < Duration::from_secs(3), "{kto}: {:?}", t.elapsed());
    }
}

/// Punkt „dom” musi być związany z tą rozmową i z tą osobą.
#[tokio::test(flavor = "multi_thread")]
async fn podmieniony_dom_odrzucony() {
    let mut s = Swiat::nowy(1).await;
    s.granice.od_osoby = (10, Duration::from_secs(600));
    let mut b = s.komputer().await;
    let obcy = Tozsamosc::losowa();
    let p = punkt(&obcy, &s.przekazniki[0]).await;
    for co in ["dobry", "zły skrót", "cudzy punkt", "drzwi zamiast domu"] {
        let (_c, mut w, mut r, nr, pukam) = recznie(&obcy, &p, &b).await;
        let mut u_b = b.karta().await;
        u_b.decyzje.send(D::Otworz).await.unwrap();
        let Wiadomosc::Otwieram { drzwi: ich, zobowiazanie: z } = r.czytaj().await.unwrap().0 else { panic!() };
        let sas = Sas::new();
        w.pisz(&Wiadomosc::Klucz { sas: sas.public_key().to_base64() }).await.unwrap();
        let Wiadomosc::Klucz { sas: ich_sas } = r.czytaj().await.unwrap().0 else { panic!() };
        let ich_sas = vodozemac::Curve25519PublicKey::from_base64(&ich_sas).unwrap();
        assert_eq!(zobowiazanie(&ich_sas, &pukam), z);
        let moje = match serde_json::from_slice(&pukam).unwrap() {
            Wiadomosc::Pukam { drzwi, .. } => drzwi,
            _ => panic!(),
        };
        let ws = Wspolne::nowe(sas, ich_sas, Rola::Pukajacy, &nr, &moje, &ich).unwrap();
        w.pisz(&Wiadomosc::Zgadza).await.unwrap();
        assert_eq!(do_slow(&mut u_b).await.1, ws.slowa());
        u_b.decyzje.send(D::Zgadza).await.unwrap();
        assert_eq!(r.czytaj().await.unwrap().0, Wiadomosc::Zgadza);
        let dom = match co {
            "cudzy punkt" => Tozsamosc::losowa().podpisz_punkt(Punkt::Dom, teraz_ms()),
            "drzwi zamiast domu" => obcy.podpisz_punkt(Punkt::Drzwi, teraz_ms()),
            _ => obcy.podpisz_punkt(Punkt::Dom, teraz_ms()),
        };
        let mac = if co == "zły skrót" { ws.mac(&moje) } else { ws.mac(&dom) };
        w.pisz(&Wiadomosc::Dom { dom, mac }).await.unwrap();
        let Wiadomosc::Dom { dom: ich_dom, mac } = r.czytaj().await.unwrap().0 else { panic!() };
        assert!(ws.sprawdz_mac(&ich_dom, &mac));
        let wynik = wynik(&mut u_b).await;
        assert_eq!(wynik.as_ref().err(), if co == "dobry" { None } else { Some(&PowodKonca::Rozne) }, "{co}");
    }
}

/// Śmieci zamiast pukania, za długa wiadomość i cudzy podpisany punkt nie pokazują żadnej karty.
#[tokio::test(flavor = "multi_thread")]
async fn smieci_pod_drzwiami_nie_budza_czlowieka() {
    let s = Swiat::nowy(1).await;
    let mut b = s.komputer().await;
    let (obcy, ktos) = (Tozsamosc::losowa(), Tozsamosc::losowa());
    let p = punkt(&obcy, &s.przekazniki[0]).await;
    let pukam = |drzwi| Wiadomosc::Pukam { wersja: PROTOKOL, nr: Nr::losowy(), drzwi };
    let ramka = |w: &Wiadomosc| {
        let t = serde_json::to_vec(w).unwrap();
        [&(t.len() as u32).to_le_bytes()[..], &t].concat()
    };
    for (co, b2) in [
        ("śmieci", b"GET / HTTP/1.1\r\n\r\n".to_vec()),
        ("za długa", [&5_000_000u32.to_le_bytes()[..], &[b' '; 9000]].concat()),
        ("skradziony podpis", ramka(&pukam(ktos.podpisz_punkt(Punkt::Drzwi, teraz_ms())))),
        ("nieważny", ramka(&pukam(obcy.podpisz_punkt(Punkt::Drzwi, teraz_ms() - 40 * DOBA_MS)))),
        ("dom zamiast drzwi", ramka(&pukam(obcy.podpisz_punkt(Punkt::Dom, teraz_ms())))),
        ("inna wiadomość", ramka(&Wiadomosc::Zgadza)),
    ] {
        let c = p.connect(b.punkt.addr(), ALPN_DRZWI).await.unwrap();
        let (mut w, _r) = c.open_bi().await.unwrap();
        w.write_all(&b2).await.unwrap();
        timeout(Duration::from_secs(3), c.closed()).await.unwrap_or_else(|_| panic!("{co}: dalej trzymamy obcego"));
    }
    assert!(b.pukania.try_recv().is_err());
    let _c = recznie(&obcy, &p, &b).await;
    b.karta().await;
}

/// Prawdziwy, ciężki kod: nie blokuje sieci i dwa naraz nie zajmują podwójnej pamięci.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn prawdziwy_kod_liczy_sie_obok() {
    let l = Arc::new(Liczydlo::prawdziwe());
    let (a, b) = (Tozsamosc::losowa().klucz(), Tozsamosc::losowa().klucz());
    let t = Instant::now();
    let (l1, l2) = (l.clone(), l.clone());
    let liczenie = tokio::spawn(async move { tokio::join!(l1.kod(&a), l2.kod(&b)) });
    let mut najdluzej = Duration::ZERO;
    while !liczenie.is_finished() {
        let t = Instant::now();
        tokio::time::sleep(Duration::from_millis(10)).await;
        najdluzej = najdluzej.max(t.elapsed());
    }
    let (ka, kb) = liczenie.await.unwrap();
    println!("dwa kody {:?}, najdłuższa przerwa {najdluzej:?}", t.elapsed());
    assert!(ka.is_some() && kb.is_some() && najdluzej < Duration::from_millis(250), "{najdluzej:?}");
    let t = Instant::now();
    assert_eq!(l.kod(&a).await, ka);
    assert!(t.elapsed() < Duration::from_millis(5), "drugi raz z pamięci");
}

#[allow(dead_code)] // pola `Tor` czyta tylko kod właściwy, a tu pilnujemy, żeby dało się go wysłać między wątkami
fn tor_da_sie_wyslac(t: Tor) -> impl Send {
    t
}
