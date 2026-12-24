//! Udawane łącze: strumienie z tą samą umową co prawdziwe (porzucony bez zamknięcia zrywa się, a niedoręczone przepada),
//! dwanaście miejsc na osobę i zrywanie wszystkiego po zadanej liczbie bajtów.

use std::{
    collections::VecDeque,
    io,
    pin::Pin,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
    task::{Context, Poll, Waker},
};

use async_trait::async_trait;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{Mutex as Zamek, OwnedSemaphorePermit, Semaphore},
    task::JoinSet,
};
use wspolne::{
    Klucz,
    styki::{BladSieci, Kanal, Pliki, Strumien},
};

const BUFOR: usize = 64 << 10;

#[derive(Default)]
struct Rura {
    dane: VecDeque<u8>,
    zamknieta: bool,
    zerwana: bool,
    czytelnik: Option<Waker>,
    pisarz: Option<Waker>,
}

impl Rura {
    fn obudz(&mut self) {
        for w in [self.czytelnik.take(), self.pisarz.take()].into_iter().flatten() {
            w.wake();
        }
    }
    fn zerwij(&mut self) {
        self.zerwana = true;
        self.dane.clear();
        self.obudz();
    }
}

/// Ile bajtów przepuści całe łącze, zanim zerwie wszystko, co jest otwarte.
struct Limit {
    zostalo: AtomicU64,
    rury: Mutex<Vec<Arc<Mutex<Rura>>>>,
}

impl Limit {
    fn przepusc(&self, n: usize) -> bool {
        let zostalo = self.zostalo.fetch_update(Relaxed, Relaxed, |z| Some(z.saturating_sub(n as u64))).unwrap_or(0);
        if zostalo > n as u64 {
            return true;
        }
        for r in self.rury.lock().unwrap().drain(..) {
            r.lock().unwrap().zerwij();
        }
        false
    }
}

struct Pisak {
    rura: Arc<Mutex<Rura>>,
    limit: Arc<Limit>,
    _miejsce: Option<Arc<OwnedSemaphorePermit>>,
}
struct Czytnik {
    rura: Arc<Mutex<Rura>>,
    _miejsce: Option<Arc<OwnedSemaphorePermit>>,
}

impl AsyncWrite for Pisak {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, b: &[u8]) -> Poll<io::Result<usize>> {
        let n = {
            let mut r = self.rura.lock().unwrap();
            if r.zerwana || r.zamknieta {
                return Poll::Ready(Err(io::ErrorKind::ConnectionReset.into()));
            }
            let miejsce = BUFOR - r.dane.len();
            if miejsce == 0 {
                r.pisarz = Some(cx.waker().clone());
                return Poll::Pending;
            }
            b.len().min(miejsce)
        };
        if !self.limit.przepusc(n) {
            return Poll::Ready(Err(io::ErrorKind::ConnectionReset.into()));
        }
        let mut r = self.rura.lock().unwrap();
        r.dane.extend(&b[..n]);
        r.obudz();
        Poll::Ready(Ok(n))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        let mut r = self.rura.lock().unwrap();
        if r.zerwana {
            return Poll::Ready(Err(io::ErrorKind::ConnectionReset.into()));
        }
        r.zamknieta = true;
        r.obudz();
        Poll::Ready(Ok(()))
    }
}

impl AsyncRead for Czytnik {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, b: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let mut r = self.rura.lock().unwrap();
        if r.zerwana {
            return Poll::Ready(Err(io::ErrorKind::ConnectionReset.into()));
        }
        if r.dane.is_empty() {
            if r.zamknieta {
                return Poll::Ready(Ok(()));
            }
            r.czytelnik = Some(cx.waker().clone());
            return Poll::Pending;
        }
        let n = r.dane.len().min(b.remaining());
        let kawalek: Vec<u8> = r.dane.drain(..n).collect();
        b.put_slice(&kawalek);
        r.obudz();
        Poll::Ready(Ok(()))
    }
}

impl Drop for Pisak {
    fn drop(&mut self) {
        let mut r = self.rura.lock().unwrap();
        if !r.zamknieta {
            r.zerwij();
        }
    }
}
impl Drop for Czytnik {
    fn drop(&mut self) {
        let mut r = self.rura.lock().unwrap();
        // Druga strona dowie się dopiero przy pisaniu, ale to, co już wysłała, i tak przepadło
        if !(r.zamknieta && r.dane.is_empty()) {
            r.zerwana = true;
            r.obudz();
        }
    }
}

fn para(limit: &Arc<Limit>, miejsce: Arc<OwnedSemaphorePermit>) -> (Strumien, Strumien) {
    let rury: [Arc<Mutex<Rura>>; 2] = Default::default();
    limit.rury.lock().unwrap().extend(rury.iter().cloned());
    let koniec = |a: usize, b: usize, m: Option<Arc<OwnedSemaphorePermit>>| Strumien {
        pisz: Box::new(Pisak { rura: rury[a].clone(), limit: limit.clone(), _miejsce: m.clone() }),
        czytaj: Box::new(Czytnik { rura: rury[b].clone(), _miejsce: m }),
    };
    (koniec(0, 1, Some(miejsce)), koniec(1, 0, None))
}

/// Kanał od nadawcy prosto do `strumien` odbiorcy.
pub struct Lacze {
    odbiorca: Arc<dyn Pliki>,
    kto: Klucz,
    limit: Arc<Limit>,
    miejsca: Arc<Semaphore>,
    zadania: Zamek<JoinSet<()>>,
    pub otwartych: AtomicUsize,
}

impl Lacze {
    pub fn nowe(odbiorca: Arc<dyn Pliki>, kto: Klucz) -> Arc<Self> {
        Self::zrywane(odbiorca, kto, u64::MAX)
    }
    pub fn zrywane(odbiorca: Arc<dyn Pliki>, kto: Klucz, po: u64) -> Arc<Self> {
        Arc::new(Self {
            odbiorca,
            kto,
            limit: Arc::new(Limit { zostalo: AtomicU64::new(po), rury: Mutex::default() }),
            miejsca: Arc::new(Semaphore::new(12)),
            zadania: Zamek::default(),
            otwartych: AtomicUsize::new(0),
        })
    }
    /// Ile bajtów poszło w obie strony.
    pub fn poszlo(&self) -> u64 {
        u64::MAX - self.limit.zostalo.load(Relaxed)
    }
    /// Surowy strumień, do udawania złej strony.
    pub async fn surowy(&self) -> Strumien {
        self.otworz().await.unwrap()
    }
    /// Czeka, aż odbiorca skończy obsługiwać wszystkie strumienie.
    pub async fn ucichnij(&self) {
        let mut z = self.zadania.lock().await;
        while z.join_next().await.is_some() {}
    }
}

#[async_trait]
impl Kanal for Lacze {
    async fn otworz(&self) -> Result<Strumien, BladSieci> {
        if self.limit.zostalo.load(Relaxed) == 0 {
            return Err(BladSieci::BrakDrogiWprost);
        }
        let miejsce = self.miejsca.clone().acquire_owned().await.map_err(|_| BladSieci::PozaZasiegiem)?;
        self.otwartych.fetch_add(1, Relaxed);
        let (moj, jego) = para(&self.limit, Arc::new(miejsce));
        let (o, kto) = (self.odbiorca.clone(), self.kto);
        self.zadania.lock().await.spawn(async move { o.strumien(kto, jego).await });
        Ok(moj)
    }
}
