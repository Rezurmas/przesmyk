//! Kod z klucza. Liczy się sekundę i zajmuje 256 MB, więc w całym programie tylko jeden naraz i nie na wątku sieci.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use tokio::{sync::Semaphore, task::spawn_blocking};
use wspolne::{Klucz, kod::Kod};

static JEDEN: Semaphore = Semaphore::const_new(1);
const PAMIETAMY: usize = 64;

pub struct Liczydlo {
    licz: fn(&Klucz) -> Kod,
    kolejka: &'static Semaphore,
    znane: Mutex<VecDeque<(Klucz, Kod)>>,
}

impl Liczydlo {
    pub fn prawdziwe() -> Self {
        Self { licz: Kod::z_klucza, kolejka: &JEDEN, znane: Mutex::default() }
    }

    /// Lekkie liczenie do prób. Nie stoi w kolejce za ciężkim, które obok sprawdza inna próba.
    #[cfg(test)]
    pub fn udawane(licz: fn(&Klucz) -> Kod) -> Self {
        static WIELE: Semaphore = Semaphore::const_new(100);
        Self { licz, kolejka: &WIELE, znane: Mutex::default() }
    }

    fn znany(&self, k: &Klucz) -> Option<Kod> {
        let z = self.znane.lock().unwrap_or_else(PoisonError::into_inner);
        z.iter().find(|(klucz, _)| klucz == k).map(|(_, kod)| *kod)
    }

    pub async fn kod(&self, k: &Klucz) -> Option<Kod> {
        if let Some(kod) = self.znany(k) {
            return Some(kod);
        }
        let jeden = self.kolejka.acquire().await.ok()?;
        if let Some(kod) = self.znany(k) {
            return Some(kod);
        }
        let (licz, klucz) = (self.licz, *k);
        // Pozwolenie wchodzi do środka: porzucone liczenie trwa dalej i dalej zajmuje pamięć
        let kod = spawn_blocking(move || {
            let _jeden = jeden;
            licz(&klucz)
        });
        let kod = kod.await.ok()?;
        let mut z = self.znane.lock().unwrap_or_else(PoisonError::into_inner);
        z.truncate(PAMIETAMY - 1);
        z.push_front((*k, kod));
        Some(kod)
    }
}
