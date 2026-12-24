//! Udawane domowe łącze: prędkość, opóźnienie, kolejka routera i zerwanie. Strona A ma tylko gniazdo IPv4,
//! a B tylko IPv6, więc nie da się go ominąć. Obok stoi prawdziwy przekaźnik, a przed nim pośrednik, który liczy
//! bajty, dodaje opóźnienie i też daje się przerwać.

use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, UdpSocket},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use iroh::RelayUrl;
use rand::Rng as _;
use socket2::{Domain, Protocol, Socket, Type};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream, tcp},
};

use crate::punkty::Gniazda;

fn gniazdo(adres: SocketAddr) -> UdpSocket {
    let s = Socket::new(Domain::for_address(adres), Type::DGRAM, Some(Protocol::UDP)).expect("gniazdo");
    if adres.is_ipv6() {
        s.set_only_v6(true).expect("tylko IPv6");
    }
    s.set_recv_buffer_size(16 << 20).expect("bufor");
    s.set_send_buffer_size(8 << 20).expect("bufor");
    s.bind(&adres.into()).expect("port");
    s.into()
}

fn czekaj_do(kiedy: Instant) {
    loop {
        let zostalo = kiedy.saturating_duration_since(Instant::now());
        if zostalo < Duration::from_micros(30) {
            return;
        }
        if zostalo > Duration::from_micros(2500) {
            thread::sleep(zostalo - Duration::from_micros(2000));
        } else {
            thread::yield_now();
        }
    }
}

#[derive(Clone, Copy)]
pub struct Opis {
    pub mbit: f64,
    /// W jedną stronę.
    pub opoznienie: Duration,
    pub kolejka: Duration,
}

impl Default for Opis {
    fn default() -> Self {
        Self { mbit: 200.0, opoznienie: Duration::from_millis(5), kolejka: Duration::from_millis(200) }
    }
}

struct Kierunek {
    wej: UdpSocket,
    wyj: UdpSocket,
    /// Dokąd oddać. Nieznane, dopóki tamta strona się nie odezwie albo nie poda portu.
    cel: SocketAddr,
    opis: Opis,
    ciete: Arc<AtomicBool>,
}

fn pusc(k: Kierunek) {
    let (tx, rx) = mpsc::channel::<(Instant, Vec<u8>)>();
    let bajty_s = k.opis.mbit * 1e6 / 8.0;
    let (ciete, wyj) = (k.ciete.clone(), k.wyj);
    k.wej.set_read_timeout(Some(Duration::from_millis(500))).expect("czas");
    thread::spawn(move || {
        let mut buf = vec![0u8; 65536];
        let mut wolne = Instant::now();
        loop {
            let n = match k.wej.recv_from(&mut buf) {
                Ok((n, _)) => n,
                // 10054: po drugiej stronie nikogo chwilowo nie ma.
                Err(e) if e.raw_os_error() == Some(10054) => continue,
                // Koniec próby poznajemy po tym, że nikt już nie trzyma uchwytu.
                Err(_) if Arc::strong_count(&k.ciete) > 4 => continue,
                Err(_) => return,
            };
            let teraz = Instant::now();
            if k.ciete.load(Relaxed) || wolne.saturating_duration_since(teraz) > k.opis.kolejka {
                continue;
            }
            wolne = wolne.max(teraz) + Duration::from_secs_f64((n + 28) as f64 / bajty_s);
            if tx.send((wolne + k.opis.opoznienie, buf[..n].to_vec())).is_err() {
                return;
            }
        }
    });
    thread::spawn(move || {
        for (kiedy, dane) in rx {
            czekaj_do(kiedy);
            if !ciete.load(Relaxed) {
                let _ = wyj.send_to(&dane, k.cel);
            }
        }
    });
}

pub struct Lacze {
    pub ciete: Arc<AtomicBool>,
    pub a: Gniazda,
    pub b: Gniazda,
}

impl Lacze {
    pub fn nowe(opis: Opis) -> Self {
        // Porty dla programów trzeba znać wcześniej, więc bierzemy wolne i od razu oddajemy. Spoza zakresu, z którego Windows
        // rozdaje porty wszystkim, bo oddany stamtąd potrafi w tej samej chwili dostać próba obok.
        let wolny = |ip: IpAddr| loop {
            let adres = SocketAddr::new(ip, rand::rng().random_range(20_000..45_000));
            if UdpSocket::bind(adres).is_ok() {
                break adres;
            }
        };
        let (a, b) = (wolny(Ipv4Addr::LOCALHOST.into()), wolny(Ipv6Addr::LOCALHOST.into()));
        let od_a = gniazdo((Ipv4Addr::LOCALHOST, 0).into());
        let od_b = gniazdo((Ipv6Addr::LOCALHOST, 0).into());
        let (dla_a, dla_b) = (od_a.local_addr().expect("adres"), od_b.local_addr().expect("adres"));
        let ciete = Arc::new(AtomicBool::new(false));
        let kopia = |s: &UdpSocket| s.try_clone().expect("gniazdo");
        pusc(Kierunek { wej: kopia(&od_a), wyj: kopia(&od_b), cel: b, opis, ciete: ciete.clone() });
        pusc(Kierunek { wej: od_b, wyj: od_a, cel: a, opis, ciete: ciete.clone() });
        Self {
            ciete,
            a: Gniazda::Dokladnie { gniazda: vec![a], ogloszone: vec![dla_b] },
            b: Gniazda::Dokladnie { gniazda: vec![b], ogloszone: vec![dla_a] },
        }
    }

    pub fn tnij(&self, tak: bool) {
        self.ciete.store(tak, Relaxed);
    }
}

pub struct Przekaznik {
    _serwer: iroh_relay::server::Server,
    posrednik: tokio::task::JoinHandle<()>,
    pub url: RelayUrl,
    pub bajty: Arc<AtomicU64>,
    ciete: Arc<AtomicBool>,
}

impl Drop for Przekaznik {
    fn drop(&mut self) {
        self.posrednik.abort();
    }
}

async fn przelewaj(
    mut r: tcp::OwnedReadHalf,
    mut w: tcp::OwnedWriteHalf,
    opoznienie: Duration,
    bajty: Arc<AtomicU64>,
    ciete: Arc<AtomicBool>,
) {
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<(tokio::time::Instant, Vec<u8>)>();
    tokio::spawn(async move {
        while let Some((kiedy, dane)) = rx.recv().await {
            tokio::time::sleep_until(kiedy).await;
            if w.write_all(&dane).await.is_err() {
                return;
            }
        }
        let _ = w.shutdown().await;
    });
    let mut buf = vec![0u8; 65536];
    while let Ok(n) = r.read(&mut buf).await {
        if n == 0 || ciete.load(Relaxed) {
            return;
        }
        bajty.fetch_add(n as u64, Relaxed);
        if tx.send((tokio::time::Instant::now() + opoznienie, buf[..n].to_vec())).is_err() {
            return;
        }
    }
}

impl Przekaznik {
    pub async fn nowy(opoznienie: Duration) -> Self {
        let l = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await.expect("port pośrednika");
        let url: RelayUrl = format!("http://{}", l.local_addr().expect("adres")).parse().expect("adres przekaźnika");
        let mut rc = iroh_relay::server::RelayConfig::new((Ipv4Addr::LOCALHOST, 0));
        rc.relay_urls = Some(iroh_relay::server::RelayUrls::new([url.clone()]).expect("adres przekaźnika"));
        let mut sc = iroh_relay::server::ServerConfig::default();
        sc.relay = Some(rc);
        let serwer = iroh_relay::server::Server::spawn(sc).await.expect("przekaźnik");
        let prawdziwy = serwer.http_addr().expect("adres przekaźnika");
        let (bajty, ciete) = (Arc::new(AtomicU64::new(0)), Arc::new(AtomicBool::new(false)));
        let (b2, c2) = (bajty.clone(), ciete.clone());
        let posrednik = tokio::spawn(async move {
            while let Ok((k, _)) = l.accept().await {
                let (bajty, ciete) = (b2.clone(), c2.clone());
                if ciete.load(Relaxed) {
                    continue;
                }
                tokio::spawn(async move {
                    let Ok(s) = TcpStream::connect(prawdziwy).await else { return };
                    let _ = (k.set_nodelay(true), s.set_nodelay(true));
                    let ((kr, kw), (sr, sw)) = (k.into_split(), s.into_split());
                    let (b, c) = (bajty.clone(), ciete.clone());
                    // Przerwany pośrednik zamyka gniazda, tak jak przekaźnik, który padł.
                    let zamkniecie = async {
                        while !ciete.load(Relaxed) {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                        }
                    };
                    tokio::select! {
                        _ = async { tokio::join!(przelewaj(kr, sw, opoznienie, bajty, ciete.clone()), przelewaj(sr, kw, opoznienie, b, c)) } => {}
                        _ = zamkniecie => {}
                    }
                });
            }
        });
        Self { _serwer: serwer, posrednik, url, bajty, ciete }
    }

    pub fn tnij(&self, tak: bool) {
        self.ciete.store(tak, Relaxed);
    }

    pub fn ile(&self) -> u64 {
        self.bajty.load(Relaxed)
    }
}
