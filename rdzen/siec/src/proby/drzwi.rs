use std::{
    io::Write,
    sync::{Arc, Mutex},
    time::Duration,
};

use async_trait::async_trait;
use iroh::{
    Endpoint, EndpointAddr, EndpointId, RelayUrl, SecretKey, TransportAddr,
    endpoint::{Connection, presets},
};
use tracing_subscriber::fmt::MakeWriter;
use wspolne::{
    protokol::ALPN_DRZWI,
    styki::{Cel, Spotkanie},
    tozsamosc::Punkt,
};

use super::{lacze::Przekaznik, strona::*};
use crate::{czasy::Czasy, obcy::Obcy, punkty::Gniazda};

const S: fn(u64) -> Duration = Duration::from_secs;
const RAMKI_Z_ADRESEM: [&str; 3] = ["ADDRESS", "REACH_OUT", "OBSERVED"];

/// Drzwi, które tylko odbijają to, co dostały. Prawdziwe ma skrzynia `spotkanie`.
struct Echo;

async fn odbijaj(p: Connection) {
    while let Ok((mut s, mut r)) = p.accept_bi().await {
        let Ok(b) = r.read_to_end(1000).await else { return };
        let _ = (s.write_all(&b).await, s.finish());
    }
}

#[async_trait]
impl Obcy for Echo {
    async fn obsluz(&self, p: Connection) {
        odbijaj(p).await
    }
    fn zapukaj(&self, _: Cel) -> Spotkanie {
        unreachable!("ta próba nie puka kodem")
    }
    fn przyjmuj_nowych(&self, _: bool) {}
    fn moj_przekaznik(&self, _: RelayUrl) {}
}

#[derive(Clone, Default)]
struct Dziennik(Arc<Mutex<Vec<u8>>>);

impl Write for Dziennik {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.0.lock().expect("dziennik").extend_from_slice(b);
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl MakeWriter<'_> for Dziennik {
    type Writer = Self;
    fn make_writer(&self) -> Self {
        self.clone()
    }
}

struct Obejrzane {
    /// Odszyfrowane ramki od nas, które niosą jakikolwiek adres.
    ramki: Vec<String>,
    /// Ile w ogóle ramek od nas zobaczył obcy. Zero znaczyłoby, że próba niczego nie sprawdza.
    wszystkich: usize,
    znane_adresy: Vec<TransportAddr>,
}

/// Obcy na osobnym wątku: zwykły punkt iroh, który próbuje wszystkiego, i pełny dziennik tego, co od nas odebrał.
/// `dzwoni`: łączy się z podanym adresem. Inaczej czeka na nasze połączenie, a swój klucz oddaje przez `klucz`.
fn obcy(url: RelayUrl, dzwoni: Option<(EndpointAddr, Vec<u8>)>, klucz: std::sync::mpsc::Sender<EndpointId>, alpn: Vec<u8>) -> Obejrzane {
    let dziennik = Dziennik::default();
    let sluchacz = tracing_subscriber::fmt().with_env_filter("noq_proto=trace").with_ansi(false).with_writer(dziennik.clone()).finish();
    let znane_adresy = tracing::subscriber::with_default(sluchacz, || {
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().expect("środowisko");
        rt.block_on(async {
            let punkt = Endpoint::builder(presets::Minimal)
                .secret_key(SecretKey::generate())
                .alpns(vec![alpn])
                .relay_mode(iroh::RelayMode::custom([url]))
                .clear_ip_transports()
                .bind_addr("127.0.0.1:0")
                .expect("adres")
                .bind()
                .await
                .expect("punkt obcego");
            punkt.online().await;
            let _ = klucz.send(punkt.id());
            let (p, id) = match dzwoni {
                Some((adres, alpn)) => (punkt.connect(adres.clone(), &alpn).await.expect("połączenie"), adres.id),
                None => {
                    let p = tokio::time::timeout(S(15), punkt.accept()).await.expect("nikt nie zadzwonił").expect("koniec").await;
                    let p = p.expect("połączenie");
                    let id = p.remote_id();
                    (p, id)
                }
            };
            let echo = tokio::spawn(odbijaj(p.clone()));
            for _ in 0..12 {
                if let Ok((mut s, mut r)) = p.open_bi().await {
                    let _ = (s.write_all(b"puk").await, s.finish());
                    let _ = tokio::time::timeout(S(1), r.read_to_end(1000)).await;
                }
                tokio::time::sleep(Duration::from_millis(250)).await;
            }
            echo.abort();
            let znane = punkt.remote_info(id).await.map(|i| i.into_addrs().map(|a| a.addr().clone()).collect()).unwrap_or_default();
            punkt.close().await;
            znane
        })
    });
    let tekst = String::from_utf8_lossy(&dziennik.0.lock().expect("dziennik")).into_owned();
    let odebrane: Vec<&str> = tekst.lines().filter_map(|l| l.split_once("got frame ").map(|(_, r)| r)).collect();
    let ramki = odebrane.iter().filter(|r| RAMKI_Z_ADRESEM.iter().any(|x| r.contains(x))).map(|r| r.to_string()).collect();
    Obejrzane { ramki, wszystkich: odebrane.len(), znane_adresy }
}

#[test]
fn drzwi_nie_zdradzaja_adresu() {
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(3).enable_all().build().expect("środowisko");
    let _w_srodku = rt.enter();
    let (p, a, ta) = rt.block_on(async {
        let p = Przekaznik::nowy(Duration::from_millis(1)).await;
        let (ta, _) = dwoje();
        // Dom ma prawdziwe gniazdo i podstawiony adres z internetu. Drzwi nie mogą zdradzić ani jednego, ani drugiego.
        let gniazda = Gniazda::Dokladnie {
            gniazda: vec!["127.0.0.1:0".parse().expect("adres")],
            ogloszone: vec!["203.0.113.7:4444".parse().expect("adres")],
        };
        let a = strona(&ta, gniazda, std::slice::from_ref(&p.url), Czasy::default()).await;
        assert!(a.wezel.obcy.set(Arc::new(Echo)).is_ok());
        a.wezel.punkty.dom.online().await;
        a.wezel.punkty.drzwi.online().await;
        (p, a, ta)
    });
    let url = p.url.clone();
    let adres = |ktory| {
        let id = EndpointId::from_bytes(ta.punkt(ktory).bajty()).expect("klucz");
        EndpointAddr::new(id).with_relay_url(url.clone())
    };

    let obejrzyj = |punkt: Endpoint, my_dzwonimy: bool, ktory: Punkt, alpn: &[u8]| {
        let (tx, rx) = std::sync::mpsc::channel();
        let (url, alpn2, cel) = (url.clone(), alpn.to_vec(), (!my_dzwonimy).then(|| (adres(ktory), alpn.to_vec())));
        let watek = std::thread::spawn(move || obcy(url, cel, tx, alpn2));
        if my_dzwonimy {
            let do_obcego = EndpointAddr::new(rx.recv().expect("klucz obcego")).with_relay_url(p.url.clone());
            rt.block_on(async {
                let polaczenie = punkt.connect(do_obcego, alpn).await.expect("połączenie z obcym");
                odbijaj(polaczenie).await;
            });
        }
        watek.join().expect("obcy")
    };

    for my_dzwonimy in [false, true] {
        let o = obejrzyj(a.wezel.punkty.drzwi.clone(), my_dzwonimy, Punkt::Drzwi, ALPN_DRZWI);
        assert!(o.wszystkich > 20, "dziennik obcego jest pusty, więc niczego nie sprawdza");
        assert_eq!(o.ramki, Vec::<String>::new(), "my dzwonimy: {my_dzwonimy}");
        assert!(o.znane_adresy.iter().all(|x| matches!(x, TransportAddr::Relay(_))), "{:?}", o.znane_adresy);
    }
    // Ten sam sposób szukania na zwykłym punkcie musi coś znaleźć, inaczej cisza powyżej nic nie znaczy.
    let zwykly = rt.block_on(async {
        Endpoint::builder(presets::Minimal)
            .secret_key(SecretKey::generate())
            .relay_mode(iroh::RelayMode::custom([url.clone()]))
            .clear_ip_transports()
            .bind_addr("127.0.0.1:0")
            .expect("adres")
            .external_addr("203.0.113.7:4444".parse().expect("adres"))
            .bind()
            .await
            .expect("zwykły punkt")
    });
    let o = obejrzyj(zwykly, true, Punkt::Drzwi, ALPN_DRZWI);
    assert!(!o.ramki.is_empty(), "szukanie nie znajduje adresu nawet tam, gdzie jest");
    rt.block_on(a.siec.zamknij());
}
