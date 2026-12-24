//! Kiedy dzwonić do osoby jeszcze raz. Sam rozkład, bez sieci.

use std::time::Duration;

use crate::czasy::Czasy;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Potrzeba {
    /// Nie ma żadnego połączenia.
    Poza,
    /// Jest połączenie, ale nie wprost.
    Wprost,
    /// Jest wszystko, czego trzeba.
    Nic,
}

/// Rytm dzwonienia jednym torem do jednej osoby. Czas podaje opiekun, liczony od dowolnej stałej chwili.
#[derive(Debug)]
pub struct Rytm {
    potrzeba: Potrzeba,
    od: Duration,
    ostatnia: Option<Duration>,
    proby: u32,
}

impl Rytm {
    pub fn nowy() -> Self {
        Self { potrzeba: Potrzeba::Nic, od: Duration::ZERO, ostatnia: None, proby: 0 }
    }

    /// Od nowa gęsto, a pierwsza próba od razu.
    pub fn od_nowa(&mut self, teraz: Duration) {
        (self.od, self.ostatnia, self.proby) = (teraz, None, 0);
    }

    /// Ruch od osoby znaczy, że jest przy komputerze, więc warto spróbować. Gdy i tak dzwonimy gęsto, nic nie zmienia.
    pub fn ruch(&mut self, teraz: Duration, czasy: &Czasy) {
        if self.potrzeba == Potrzeba::Wprost && teraz.saturating_sub(self.od) >= czasy.szukanie[2].0 {
            self.od_nowa(teraz);
        }
    }

    /// Ile prób z rzędu nic nie dało.
    pub fn proby(&self) -> u32 {
        self.proby
    }

    /// Czy dzwonić teraz. Prawda liczy się od razu jako próba.
    pub fn dzwonic(&mut self, potrzeba: Potrzeba, teraz: Duration, czasy: &Czasy) -> bool {
        if potrzeba != self.potrzeba {
            let bylo = std::mem::replace(&mut self.potrzeba, potrzeba);
            self.od_nowa(teraz);
            // Świeżemu połączeniu przez przekaźnik biblioteka sama szuka drogi wprost, więc z próbą chwilę czekamy.
            if potrzeba == Potrzeba::Wprost && bylo != Potrzeba::Nic {
                self.ostatnia = Some(teraz);
            }
        }
        if potrzeba == Potrzeba::Nic {
            return false;
        }
        let minelo = self.ostatnia.is_none_or(|o| teraz.saturating_sub(o) >= self.odstep(teraz, czasy));
        if minelo {
            self.ostatnia = Some(teraz);
            self.proby = self.proby.saturating_add(1);
        }
        minelo
    }

    fn odstep(&self, teraz: Duration, czasy: &Czasy) -> Duration {
        match self.potrzeba {
            Potrzeba::Nic => Duration::MAX,
            Potrzeba::Poza => {
                let n = self.proby.saturating_sub(1).min(16) as i32;
                czasy.poza_od.mul_f64(1.5f64.powi(n)).min(czasy.poza_do)
            }
            Potrzeba::Wprost => {
                let trwa = teraz.saturating_sub(self.od);
                czasy.szukanie.iter().rev().find(|(od, _)| trwa >= *od).map_or(czasy.szukanie[0].1, |(_, co)| *co)
            }
        }
    }
}

#[cfg(test)]
mod proby {
    use super::*;

    fn kiedy(potrzeba: Potrzeba, r: &mut Rytm, od: u64, do_kiedy: u64) -> Vec<u64> {
        (od..do_kiedy).filter(|s| r.dzwonic(potrzeba, Duration::from_secs(*s), &Czasy::default())).collect()
    }

    fn odstepy(t: &[u64]) -> Vec<u64> {
        t.windows(2).map(|w| w[1] - w[0]).collect()
    }

    #[test]
    fn poza_zasiegiem_coraz_rzadziej() {
        let o = odstepy(&kiedy(Potrzeba::Poza, &mut Rytm::nowy(), 0, 900));
        assert_eq!(o[0], 3);
        assert!(o.windows(2).all(|w| w[0] <= w[1]), "{o:?}");
        assert_eq!(o.last(), Some(&60));
    }

    #[test]
    fn szukanie_drogi_wprost_wedlug_rozkladu() {
        let t = kiedy(Potrzeba::Wprost, &mut Rytm::nowy(), 0, 900);
        let ile = |a: u64, b: u64| t.iter().filter(|x| (a..b).contains(*x)).count();
        assert_eq!(t[0], 0);
        assert_eq!((ile(0, 30), ile(30, 300), ile(300, 900)), (10, 27, 10));
    }

    #[test]
    fn obudzenie_i_ruch_zaczynaja_od_nowa() {
        let mut r = Rytm::nowy();
        kiedy(Potrzeba::Poza, &mut r, 0, 900);
        r.od_nowa(Duration::from_secs(900));
        assert_eq!(kiedy(Potrzeba::Poza, &mut r, 900, 904), [900, 903]);

        let mut r = Rytm::nowy();
        kiedy(Potrzeba::Wprost, &mut r, 0, 900);
        r.ruch(Duration::from_secs(900), &Czasy::default());
        assert_eq!(kiedy(Potrzeba::Wprost, &mut r, 900, 907), [900, 903, 906]);
        r.ruch(Duration::from_secs(907), &Czasy::default());
        assert_eq!(kiedy(Potrzeba::Wprost, &mut r, 907, 912), [909], "ruch w gęstym czasie nie dokłada prób");
    }

    #[test]
    fn po_powrocie_polaczenia_nie_dzwoni() {
        let mut r = Rytm::nowy();
        kiedy(Potrzeba::Poza, &mut r, 0, 100);
        assert!(kiedy(Potrzeba::Nic, &mut r, 100, 200).is_empty());
        assert_eq!(kiedy(Potrzeba::Poza, &mut r, 200, 204), [200, 203]);
    }
}
