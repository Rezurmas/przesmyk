//! Brama jednej osoby: jedyna droga od sieci do [`Odbiorca`](wspolne::styki::Odbiorca).
//!
//! Po [`Brama::zamknij`] nikt nowy nie wejdzie, a [`Brama::pusto`] wraca, gdy wyszli ci, którzy byli w środku.
//! Na tym stoi obietnica, że od wstrzymanej osoby nic już nie trafi do programu.

use std::sync::{Arc, Mutex, MutexGuard};

use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub struct Brama {
    stan: Mutex<Stan>,
    wyszedl: Notify,
    zamknieta: CancellationToken,
}

#[derive(Default)]
struct Stan {
    zamknieta: bool,
    w_srodku: usize,
}

/// Dopóki istnieje, [`Brama::pusto`] czeka.
pub struct Przepustka(Arc<Brama>);

impl Brama {
    fn stan(&self) -> MutexGuard<'_, Stan> {
        self.stan.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn wejdz(self: &Arc<Self>) -> Option<Przepustka> {
        let mut s = self.stan();
        if s.zamknieta {
            return None;
        }
        s.w_srodku += 1;
        Some(Przepustka(self.clone()))
    }

    /// Wpuszcza do środka całe wywołanie. Zamknięcie bramy porzuca je w pół kroku, bo czekanie, aż samo się skończy,
    /// mogłoby trwać wiecznie: silnik zamyka bramę z tego samego wątku, który na to wywołanie odpowiada.
    pub async fn przepusc<T>(self: &Arc<Self>, co: impl Future<Output = T>) -> Option<T> {
        let _przepustka = self.wejdz()?;
        tokio::select! {
            biased;
            _ = self.zamknieta.cancelled() => None,
            w = co => Some(w),
        }
    }

    pub fn zamknij(&self) {
        self.stan().zamknieta = true;
        self.zamknieta.cancel();
    }

    pub async fn zamknieta(&self) {
        self.zamknieta.cancelled().await
    }

    pub async fn pusto(&self) {
        loop {
            let wyszedl = self.wyszedl.notified();
            tokio::pin!(wyszedl);
            wyszedl.as_mut().enable();
            if self.stan().w_srodku == 0 {
                return;
            }
            wyszedl.await;
        }
    }

    pub fn czy_pusto(&self) -> bool {
        self.stan().w_srodku == 0
    }
}

impl Drop for Przepustka {
    fn drop(&mut self) {
        let mut s = self.0.stan();
        s.w_srodku -= 1;
        if s.w_srodku == 0 {
            self.0.wyszedl.notify_waiters();
        }
    }
}

#[cfg(test)]
mod proby {
    use std::{
        sync::atomic::{AtomicUsize, Ordering::SeqCst},
        time::Duration,
    };

    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn po_zamknieciu_nikt_nie_jest_w_srodku() {
        struct Wsrodku(Arc<AtomicUsize>);
        impl Drop for Wsrodku {
            fn drop(&mut self) {
                self.0.fetch_sub(1, SeqCst);
            }
        }
        for _ in 0..200 {
            let brama = Arc::new(Brama::default());
            let w_srodku = Arc::new(AtomicUsize::new(0));
            for i in 0..16u64 {
                let (brama, w_srodku) = (brama.clone(), w_srodku.clone());
                tokio::spawn(async move {
                    loop {
                        let praca = async {
                            w_srodku.fetch_add(1, SeqCst);
                            let _w = Wsrodku(w_srodku.clone());
                            tokio::task::yield_now().await;
                            if i % 4 == 0 {
                                std::future::pending::<()>().await;
                            }
                        };
                        if brama.przepusc(praca).await.is_none() {
                            return;
                        }
                    }
                });
            }
            tokio::time::sleep(Duration::from_micros(300)).await;
            brama.zamknij();
            brama.pusto().await;
            for _ in 0..20 {
                assert_eq!(w_srodku.load(SeqCst), 0);
                tokio::task::yield_now().await;
            }
        }
    }
}
