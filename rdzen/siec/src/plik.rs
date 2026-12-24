//! Strumień pliku, przywiązany do jednej drogi wprost.
//!
//! Gdy droga znika, strumień trzeba zerwać od razu i samemu. Zostawiony czekałby z danymi, które już przyjął,
//! a one zajmują wspólne miejsce na wysyłkę, więc stanęłyby też listy. Dlatego każdego strumienia pilnuje osobne
//! zadanie, także po `shutdown()`, aż druga strona potwierdzi całość.

use std::{
    io,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard},
    task::{Context, Poll, Waker},
    time::Duration,
};

use iroh::endpoint::Connection;
use n0_future::StreamExt;
use noq::{PathId, RecvStream, SendStream, StreamAffinity};
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    sync::{Notify, OwnedSemaphorePermit},
    time::timeout,
};
use wspolne::styki::{BladSieci, Strumien};

use crate::{brama::Brama, lacze::Lacze, osoba::Osoba, ramka, strumien::Zrywany};

const PRIORYTET: i32 = -10;
/// Druga strona mogła zobaczyć nową drogę chwilę przed nami.
const CZEKAJ_NA_DROGE: Duration = Duration::from_secs(2);

struct Wspolny {
    stan: Mutex<Stan>,
    porzucono: Notify,
    brama: Arc<Brama>,
}

struct Stan {
    pisz: Option<Zrywany>,
    czytaj: Option<RecvStream>,
    zerwany: bool,
    pisarz_odszedl: bool,
    czytelnik_odszedl: bool,
    budz_pisarza: Option<Waker>,
    budz_czytelnika: Option<Waker>,
}

struct Pisz(Arc<Wspolny>);
struct Czytaj(Arc<Wspolny>);

fn zerwany() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "droga wprost zniknęła")
}

impl Wspolny {
    fn stan(&self) -> MutexGuard<'_, Stan> {
        self.stan.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn zerwij(&self) {
        let mut s = self.stan();
        s.zerwany = true;
        if let Some(mut p) = s.pisz.take() {
            let _ = p.reset(ramka::KOD_PRZERWANE);
        }
        if let Some(mut c) = s.czytaj.take() {
            let _ = c.stop(ramka::KOD_PRZERWANE);
        }
        let budzone = [s.budz_pisarza.take(), s.budz_czytelnika.take()];
        drop(s);
        budzone.into_iter().flatten().for_each(Waker::wake);
    }

    /// Wraca, gdy strumienia nikt już nie trzyma, a wszystko, co wysłano, doszło.
    async fn skonczony(&self) {
        loop {
            let porzucono = self.porzucono.notified();
            let doszlo = {
                let s = self.stan();
                (s.pisarz_odszedl && s.czytelnik_odszedl).then(|| s.pisz.as_ref().map(|p| p.stopped()))
            };
            match doszlo {
                Some(Some(d)) => {
                    let _ = d.await;
                    return;
                }
                Some(None) => return,
                None => porzucono.await,
            }
        }
    }
}

/// `_miejsce` wraca dopiero razem z końcem strumienia, bo do tej chwili zajmuje on wspólny bufor.
async fn pilnuj(w: Arc<Wspolny>, p: Connection, droga: PathId, _miejsce: Option<OwnedSemaphorePermit>) {
    let mut drogi = p.paths_stream();
    tokio::select! {
        _ = drogi.wait_closed(droga) => {}
        _ = w.brama.zamknieta() => {}
        _ = w.skonczony() => {}
    }
    w.zerwij();
}

fn opakuj(o: &Osoba, l: &Lacze, droga: PathId, (pisz, czytaj): (Zrywany, RecvStream), miejsce: Option<OwnedSemaphorePermit>) -> Strumien {
    let stan = Stan {
        pisz: Some(pisz),
        czytaj: Some(czytaj),
        zerwany: false,
        pisarz_odszedl: false,
        czytelnik_odszedl: false,
        budz_pisarza: None,
        budz_czytelnika: None,
    };
    let w = Arc::new(Wspolny { stan: Mutex::new(stan), porzucono: Notify::new(), brama: o.brama.clone() });
    o.zadania.spawn(pilnuj(w.clone(), l.p.clone(), droga, miejsce));
    Strumien { pisz: Box::new(Pisz(w.clone())), czytaj: Box::new(Czytaj(w)) }
}

pub fn przywiaz(s: &SendStream, droga: PathId) -> bool {
    s.set_affinity(StreamAffinity::Sticky(droga)).is_ok() && s.set_priority(PRIORYTET).is_ok()
}

pub async fn otworz(o: &Arc<Osoba>) -> Result<Strumien, BladSieci> {
    o.brama.przepusc(otwieraj(o)).await.unwrap_or(Err(BladSieci::PozaZasiegiem))
}

async fn otwieraj(o: &Arc<Osoba>) -> Result<Strumien, BladSieci> {
    let miejsce = o.miejsca_plikow.clone().acquire_owned().await.ok();
    let l = o.trasy().glowna;
    let Some(l) = l else {
        // Zapas to też łączność, tylko nie taka, jakiej potrzebuje plik.
        return Err(if o.polaczona() { BladSieci::BrakDrogiWprost } else { BladSieci::PozaZasiegiem });
    };
    let droga = l.wprost().ok_or(BladSieci::BrakDrogiWprost)?;
    let otwieranie = async {
        let (s, r) = l.p.open_bi().await.ok()?;
        let mut s = Zrywany::nowy(s);
        if !przywiaz(&s, droga) {
            return None;
        }
        s.write_all(&[ramka::PLIK]).await.ok()?;
        Some((s, r))
    };
    let (s, r) = timeout(o.wezel.czasy.powitanie, otwieranie).await.ok().flatten().ok_or(BladSieci::BrakDrogiWprost)?;
    Ok(opakuj(o, &l, droga, (s, r), miejsce))
}

pub async fn przyszedl(o: &Arc<Osoba>, l: &Arc<Lacze>, s: Zrywany, r: RecvStream) {
    let mut drogi = l.p.paths_stream();
    let czekaj = async {
        loop {
            if let Some(d) = l.wprost() {
                return Some(d);
            }
            drogi.next().await?;
        }
    };
    let Ok(Some(droga)) = timeout(CZEKAJ_NA_DROGE, czekaj).await else { return };
    if przywiaz(&s, droga) {
        o.wezel.odbiorca.plik(o.klucz, opakuj(o, l, droga, (s, r), None)).await;
    }
}

impl AsyncWrite for Pisz {
    fn poll_write(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &[u8]) -> Poll<io::Result<usize>> {
        let Some(_przepustka) = self.0.brama.wejdz() else { return Poll::Ready(Err(zerwany())) };
        let mut s = self.0.stan();
        let Some(p) = s.pisz.as_mut() else { return Poll::Ready(Err(zerwany())) };
        let w = Pin::new(&mut **p).poll_write(cx, buf).map_err(io::Error::from);
        if w.is_pending() {
            s.budz_pisarza = Some(cx.waker().clone());
        }
        w
    }

    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(if self.0.stan().zerwany { Err(zerwany()) } else { Ok(()) })
    }

    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(match self.0.stan().pisz.as_mut() {
            Some(p) => {
                p.zakoncz();
                Ok(())
            }
            None => Err(zerwany()),
        })
    }
}

impl AsyncRead for Czytaj {
    fn poll_read(self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let Some(_przepustka) = self.0.brama.wejdz() else { return Poll::Ready(Err(zerwany())) };
        let mut s = self.0.stan();
        let Some(c) = s.czytaj.as_mut() else { return Poll::Ready(Err(zerwany())) };
        let w = AsyncRead::poll_read(Pin::new(c), cx, buf);
        if w.is_pending() {
            s.budz_czytelnika = Some(cx.waker().clone());
        }
        w
    }
}

impl Drop for Pisz {
    fn drop(&mut self) {
        let mut s = self.0.stan();
        s.pisarz_odszedl = true;
        if s.pisz.as_ref().is_some_and(|p| !p.zakonczony()) {
            s.pisz = None;
        }
        drop(s);
        self.0.porzucono.notify_one();
    }
}

impl Drop for Czytaj {
    fn drop(&mut self) {
        let mut s = self.0.stan();
        s.czytelnik_odszedl = true;
        // Porzucony `RecvStream` sam prosi drugą stronę, żeby przestała wysyłać.
        s.czytaj = None;
        drop(s);
        self.0.porzucono.notify_one();
    }
}
