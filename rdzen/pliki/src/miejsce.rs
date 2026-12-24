//! Wspólna rezerwacja miejsca. Dwie przesyłki naraz nie mogą liczyć na te same wolne gigabajty.

use std::{
    io,
    path::Path,
    sync::{Arc, Mutex},
};

use wspolne::styki::BladPlikow;

use crate::windows;

/// Tyle zawsze zostaje wolne na dysku właściciela.
pub const ZOSTAW: u64 = 10_000_000_000;

type Wolne = Arc<dyn Fn(&Path) -> io::Result<u64> + Send + Sync>;

#[derive(Clone)]
pub struct Miejsce {
    zostaw: u64,
    wolne: Wolne,
    /// Obiecane, ale jeszcze niezajęte na dysku.
    obiecane: Arc<Mutex<u64>>,
}

/// Obiecane miejsce jednej paczki. Porzucone wraca do wspólnej puli.
pub struct Rezerwacja {
    ile: Mutex<u64>,
    obiecane: Arc<Mutex<u64>>,
}

fn zamek<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Ile naprawdę zajmie plik: całe klastry i wpis w spisie dysku.
pub fn na_dysku(bajty: u64) -> u64 {
    bajty.div_ceil(4096).saturating_mul(4096).saturating_add(1024)
}

impl Miejsce {
    pub fn prawdziwe() -> Self {
        Self::nowe(ZOSTAW, Arc::new(windows::wolne))
    }

    /// `wolne` mówi, ile jest miejsca. W próbach można udawać mały dysk.
    pub fn nowe(zostaw: u64, wolne: Wolne) -> Self {
        Self { zostaw, wolne, obiecane: Arc::default() }
    }

    /// Zamienia dotychczasową rezerwację paczki na nową. Przy odmowie stara przepada, bo i tak nie jest potrzebna.
    pub fn zarezerwuj(&self, gdzie: &Path, ile: u64, stara: Option<Rezerwacja>) -> Result<Rezerwacja, BladPlikow> {
        drop(stara);
        let wolne = (self.wolne)(gdzie).map_err(|e| crate::bledy::dysk(&e))?;
        let mut obiecane = zamek(&self.obiecane);
        let potrzeba = obiecane.saturating_add(ile).saturating_add(self.zostaw);
        if ile > 0 && wolne < potrzeba {
            return Err(BladPlikow::BrakMiejsca);
        }
        *obiecane = obiecane.saturating_add(ile);
        Ok(Rezerwacja { ile: Mutex::new(ile), obiecane: self.obiecane.clone() })
    }
}

impl Rezerwacja {
    /// Te bajty Windows liczy już jako zajęte, więc nie trzeba ich obiecywać drugi raz.
    pub fn zajete(&self, bajty: u64) {
        let mut ile = zamek(&self.ile);
        let oddane = bajty.min(*ile);
        *ile -= oddane;
        let mut obiecane = zamek(&self.obiecane);
        *obiecane = obiecane.saturating_sub(oddane);
    }
}

impl Drop for Rezerwacja {
    fn drop(&mut self) {
        self.zajete(u64::MAX);
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn obietnice_sumuja_sie_i_wracaja() {
        let wolne = Arc::new(Mutex::new(100u64));
        let w = wolne.clone();
        let m = Miejsce::nowe(20, Arc::new(move |_| Ok(*zamek(&w))));
        let g = Path::new(r"C:\");
        let a = m.zarezerwuj(g, 50, None).unwrap();
        assert_eq!(m.zarezerwuj(g, 31, None).err(), Some(BladPlikow::BrakMiejsca));
        let b = m.zarezerwuj(g, 30, None).unwrap();
        // Plik powstał: dysk liczy go jako zajęty, więc obietnica maleje o tyle samo.
        *zamek(&wolne) = 60;
        a.zajete(40);
        assert_eq!(*zamek(&m.obiecane), 40);
        assert!(m.zarezerwuj(g, 1, None).is_err());
        // Zamiana na mniejszą w tym samym miejscu przechodzi, choć osobno by się nie zmieściła.
        let b = m.zarezerwuj(g, 25, Some(b)).unwrap();
        assert_eq!(*zamek(&m.obiecane), 35);
        drop((a, b));
        assert_eq!(*zamek(&m.obiecane), 0);
        assert!(m.zarezerwuj(g, 0, None).is_ok(), "pusta paczka nie potrzebuje miejsca");
    }

    #[test]
    fn zajmowanie_z_wielu_watkow_nic_nie_gubi() {
        let m = Miejsce::nowe(0, Arc::new(|_| Ok(u64::MAX)));
        let r = m.zarezerwuj(Path::new(r"C:\"), 80_000, None).unwrap();
        std::thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| (0..1000).for_each(|_| r.zajete(10)));
            }
        });
        assert_eq!(*zamek(&m.obiecane), 0);
    }
}
