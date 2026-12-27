//! Jeden komputer w próbie: cała sieć i odbiorca, który wszystko zapamiętuje.

use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use async_trait::async_trait;
use bytes::Bytes;
use iroh::RelayUrl;
use tokio::sync::mpsc;
use wspolne::{
    Klucz,
    styki::{Odbiorca, PunktZnany, Siec, StanLacza, Strumien, ZdarzenieSieci, Znajomy},
    tozsamosc::{Punkt, Tozsamosc},
};

use crate::{Przekazniki, Start, czasy::Czasy, osoba::Osoba, punkty::Gniazda, wezel::Wezel};

/// Odpowiada treścią listu od tyłu, żeby było widać, że odpowiedź jest do tego listu.
pub struct Skrzynka {
    pub listy: Mutex<Vec<(Klucz, Bytes)>>,
    pub bez_zapisu: AtomicBool,
    pub zapis_trwa_ms: AtomicU64,
    /// Praca, której nie da się przerwać w połowie, zanim list zostanie policzony.
    pub twarda_praca: AtomicBool,
    pub pliki: mpsc::UnboundedSender<(Klucz, Strumien)>,
}

#[async_trait]
impl Odbiorca for Skrzynka {
    async fn list(&self, od: Klucz, tresc: Bytes) -> Option<Bytes> {
        if self.twarda_praca.load(Relaxed) {
            tokio::task::block_in_place(|| std::thread::sleep(Duration::from_millis(3)));
        }
        self.listy.lock().expect("listy").push((od, tresc.clone()));
        let trwa = self.zapis_trwa_ms.load(Relaxed);
        if trwa > 0 {
            tokio::time::sleep(Duration::from_millis(trwa)).await;
        }
        (!self.bez_zapisu.load(Relaxed)).then(|| odpowiedz(&tresc))
    }
    async fn plik(&self, od: Klucz, s: Strumien) {
        let _ = self.pliki.send((od, s));
    }
}

pub fn odpowiedz(tresc: &[u8]) -> Bytes {
    tresc.iter().rev().copied().collect()
}

impl Skrzynka {
    pub fn ile(&self) -> usize {
        self.listy.lock().expect("listy").len()
    }
}

pub struct Strona {
    pub ja: Klucz,
    pub siec: Arc<dyn Siec>,
    pub wezel: Arc<Wezel>,
    pub skrzynka: Arc<Skrzynka>,
    pub pliki: mpsc::UnboundedReceiver<(Klucz, Strumien)>,
    pub zdarzenia: mpsc::Receiver<ZdarzenieSieci>,
}

pub fn petla() -> Gniazda {
    Gniazda::Port { port: None, petla: true }
}

/// Bez drogi wprost: adres, którego druga strona nie dosięgnie, bo nikt tam nie słucha.
pub fn bez_drogi_wprost() -> (Gniazda, Gniazda) {
    let g = |adres: &str| Gniazda::Dokladnie { gniazda: vec![adres.parse().expect("adres")], ogloszone: vec![] };
    (g("127.0.0.1:0"), g("[::1]:0"))
}

pub async fn strona(t: &Arc<Tozsamosc>, gniazda: Gniazda, przekazniki: &[RelayUrl], czasy: Czasy) -> Strona {
    // Dziennik przy szukaniu błędu: RUST_LOG=siec=debug i --nocapture.
    let _ = tracing_subscriber::fmt().with_env_filter(tracing_subscriber::EnvFilter::from_default_env()).try_init();
    let (pliki_tx, pliki) = mpsc::unbounded_channel();
    let skrzynka = Arc::new(Skrzynka {
        listy: Mutex::default(),
        bez_zapisu: false.into(),
        zapis_trwa_ms: 0.into(),
        twarda_praca: false.into(),
        pliki: pliki_tx,
    });
    let s = Start {
        tozsamosc: t.clone(),
        gniazda,
        petla: true,
        przekazniki: Przekazniki::tylko(przekazniki.iter().cloned()),
        czasy,
    };
    let (wezel, zdarzenia) = s.otworz(skrzynka.clone()).await.expect("start sieci");
    Strona { ja: t.klucz(), siec: crate::ruszaj(wezel.clone()), wezel, skrzynka, pliki, zdarzenia }
}

pub fn znajomy(t: &Tozsamosc, przekaznik: Option<&RelayUrl>) -> Znajomy {
    Znajomy {
        klucz: t.klucz(),
        dom: PunktZnany { punkt: t.punkt(Punkt::Dom), wersja: 1 },
        drzwi: PunktZnany { punkt: t.punkt(Punkt::Drzwi), wersja: 1 },
        przekaznik: przekaznik.map(|u| u.to_string()),
        wstrzymany: false,
    }
}

pub fn dwoje() -> (Arc<Tozsamosc>, Arc<Tozsamosc>) {
    (Arc::new(Tozsamosc::losowa()), Arc::new(Tozsamosc::losowa()))
}

/// Dwie strony z tymi samymi przekaźnikami i czasami, już wpisane sobie nawzajem na listę.
pub async fn poznani(urle: &[RelayUrl], (ga, gb): (Gniazda, Gniazda), czasy: Czasy) -> ([Arc<Tozsamosc>; 2], Strona, Strona) {
    let (ta, tb) = dwoje();
    let a = strona(&ta, ga, urle, czasy.clone()).await;
    let b = strona(&tb, gb, urle, czasy).await;
    a.siec.osoby(vec![znajomy(&tb, urle.first())]).await;
    b.siec.osoby(vec![znajomy(&ta, urle.first())]).await;
    ([ta, tb], a, b)
}

impl Strona {
    pub fn osoba(&self, klucz: Klucz) -> Option<Arc<Osoba>> {
        self.wezel.wszyscy().into_iter().find(|o| o.klucz == klucz)
    }

    /// Główne połączenie ma działającą drogę wprost.
    pub fn wprost(&self, klucz: Klucz) -> bool {
        self.osoba(klucz).and_then(|o| o.trasy().glowna).is_some_and(|l| l.wprost().is_some())
    }

    pub fn ma_zapas(&self, klucz: Klucz) -> bool {
        self.osoba(klucz).is_some_and(|o| o.lacza(crate::osoba::Tor::Zapas).0.is_some())
    }

    pub async fn list(&self, do_kogo: Klucz, tresc: &str) -> bool {
        match self.siec.list(do_kogo, Bytes::copy_from_slice(tresc.as_bytes())).await {
            Ok(o) => {
                assert_eq!(o, odpowiedz(tresc.as_bytes()));
                true
            }
            Err(_) => false,
        }
    }

    /// Czeka na zmianę łączności z tą osobą i mówi, czy jest połączenie.
    pub async fn zdarzenie(&mut self, granica: Duration, mut czy: impl FnMut(&ZdarzenieSieci) -> bool) -> Option<ZdarzenieSieci> {
        tokio::time::timeout(granica, async {
            loop {
                let z = self.zdarzenia.recv().await?;
                if czy(&z) {
                    return Some(z);
                }
            }
        })
        .await
        .ok()?
    }

    pub fn jest(z: &ZdarzenieSieci) -> bool {
        matches!(z, ZdarzenieSieci::Lacznosc { stan: StanLacza::Polaczono { .. }, .. })
    }
}

/// Czeka, aż warunek się spełni, i mówi, ile to trwało.
#[track_caller]
pub fn az(granica: Duration, co: &'static str, mut czy: impl FnMut() -> bool) -> impl Future<Output = Duration> {
    let skad = std::panic::Location::caller();
    async move {
        let start = Instant::now();
        while !czy() {
            assert!(start.elapsed() < granica, "{skad}: nie doczekałem się: {co}");
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        start.elapsed()
    }
}
