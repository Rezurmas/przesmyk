//! Prędkość i czas do końca, liczone z ostatnich kilku sekund.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use wspolne::{Nr, styki::ZdarzeniePlikow};

const OKNO: Duration = Duration::from_secs(5);

pub struct Miernik {
    nr: Nr,
    bajty: u64,
    probki: VecDeque<(Instant, u64)>,
}

impl Miernik {
    pub fn nowy(nr: Nr, bajty: u64) -> Self {
        Self { nr, bajty, probki: VecDeque::new() }
    }

    pub fn zdarzenie(&mut self, zrobione: u64, teraz: Instant) -> ZdarzeniePlikow {
        // Po ponownym przysłaniu złych kawałków licznik się cofa i stara prędkość nic nie znaczy
        if self.probki.back().is_some_and(|(_, z)| *z > zrobione) {
            self.probki.clear();
        }
        self.probki.push_back((teraz, zrobione));
        while self.probki.len() > 2 && teraz.duration_since(self.probki[1].0) >= OKNO {
            self.probki.pop_front();
        }
        let predkosc = match (self.probki.front(), self.probki.len()) {
            (Some((t, z)), 2..) => (zrobione - z) as f64 / teraz.duration_since(*t).as_secs_f64().max(0.001),
            _ => 0.0,
        };
        let reszta = self.bajty.saturating_sub(zrobione) as f64;
        let zostalo_s = (predkosc > 1000.0).then(|| (reszta / predkosc).ceil().min(f64::from(u32::MAX)) as u32);
        ZdarzeniePlikow::Postep { nr: self.nr, zrobione, bajty: self.bajty, mb_s: (predkosc / 1e6) as f32, zostalo_s }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn predkosc_z_ostatnich_sekund() {
        let mut m = Miernik::nowy(Nr::losowy(), 100_000_000);
        let t = Instant::now();
        let s = |x: f64| t + Duration::from_secs_f64(x);
        let co = |z| match z {
            ZdarzeniePlikow::Postep { mb_s, zostalo_s, .. } => (mb_s.round() as u32, zostalo_s),
            _ => unreachable!(),
        };
        assert_eq!(co(m.zdarzenie(0, s(0.0))), (0, None));
        for i in 1..=20 {
            m.zdarzenie(i * 1_000_000, s(i as f64));
        }
        assert_eq!(co(m.zdarzenie(30_000_000, s(21.0))), (3, Some(25)), "stare sekundy się nie liczą");
        assert_eq!(co(m.zdarzenie(10_000_000, s(22.0))), (0, None), "licznik się cofnął");
    }
}
