//! Pokrętło prędkości jednego połączenia, które działa w trakcie wysyłania.
//!
//! Biblioteka nie pozwala podmienić reguły na żywym połączeniu, więc reguła jest jedna i sama zagląda na pokrętło.

use std::{
    any::Any,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use noq_proto::{
    RttEstimator,
    congestion::{Controller, ControllerFactory, ControllerMetrics, CubicConfig},
};
use wspolne::styki::Predkosc;

use crate::grzeczny::{CEL, Grzeczny, Potwierdzenie};

const GRZECZNA: u64 = u64::MAX;
const PELNA: u64 = u64::MAX - 1;

/// Zero Mb/s zatrzymałoby także listy, więc najmniejszy limit to 1 Mb/s.
#[derive(Debug)]
pub struct Pokretlo(AtomicU64);

impl Pokretlo {
    pub fn nowe(p: Predkosc) -> Arc<Self> {
        let s = Self(AtomicU64::new(0));
        s.ustaw(p);
        Arc::new(s)
    }

    pub fn ustaw(&self, p: Predkosc) {
        let x = match p {
            Predkosc::Grzeczna => GRZECZNA,
            Predkosc::Pelna => PELNA,
            Predkosc::NajwyzejMbit(m) => u64::from(m.max(1)),
        };
        self.0.store(x, Relaxed);
    }

    /// W bajtach na sekundę.
    fn limit(&self) -> Option<u64> {
        let x = self.0.load(Relaxed);
        (x < PELNA).then(|| x * 1_000_000 / 8)
    }

    fn pelna(&self) -> bool {
        self.0.load(Relaxed) == PELNA
    }
}

#[derive(Debug)]
pub struct Reguly(pub Arc<Pokretlo>);

impl ControllerFactory for Reguly {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        Box::new(Regula { pokretlo: self.0.clone(), grzeczny: Grzeczny::nowy(now, mtu), cubic: None, mtu })
    }
}

#[derive(Debug)]
struct Regula {
    pokretlo: Arc<Pokretlo>,
    grzeczny: Grzeczny,
    /// Jest tylko przy pełnej prędkości i wtedy rządzi.
    cubic: Option<Box<dyn Controller>>,
    mtu: u16,
}

impl Regula {
    fn przelacz(&mut self, teraz: Instant) {
        match (self.pokretlo.pelna(), &self.cubic) {
            (true, None) => {
                let mut c = CubicConfig::default();
                c.initial_window(self.grzeczny.okno());
                self.cubic = Some(Arc::new(c).build(teraz, self.mtu));
            }
            (false, Some(c)) => {
                self.grzeczny.przejmij(c.window(), teraz);
                self.cubic = None;
            }
            _ => {}
        }
        if let Some(limit) = self.pokretlo.limit() {
            let w_obiegu = limit as f64 * (self.grzeczny.spokojny_obieg() + CEL).as_secs_f64();
            self.grzeczny.nie_wiecej((2.0 * w_obiegu) as u64);
        }
    }
}

impl Controller for Regula {
    fn on_sent(&mut self, now: Instant, bytes: u64, largest_pn: u64) {
        self.przelacz(now);
        self.grzeczny.wyslano(bytes, largest_pn);
        if let Some(c) = &mut self.cubic {
            c.on_sent(now, bytes, largest_pn);
        }
    }

    fn on_packet_sent(&mut self, now: Instant, bytes: u16, pn: u64) {
        if let Some(c) = &mut self.cubic {
            c.on_packet_sent(now, bytes, pn);
        }
    }

    fn on_cwnd_limited(&mut self) {
        if let Some(c) = &mut self.cubic {
            c.on_cwnd_limited();
        }
    }

    fn on_ack(&mut self, now: Instant, sent: Instant, bytes: u64, pn: u64, app_limited: bool, rtt: &RttEstimator) {
        match &mut self.cubic {
            Some(c) => c.on_ack(now, sent, bytes, pn, app_limited, rtt),
            None => self.grzeczny.potwierdzono(Potwierdzenie {
                teraz: now,
                wyslano: sent,
                bajty: bytes,
                pn,
                ograniczony_apka: app_limited,
                srtt: rtt.get(),
            }),
        }
    }

    fn on_end_acks(&mut self, now: Instant, in_flight: u64, app_limited: bool, largest: Option<u64>) {
        if let Some(c) = &mut self.cubic {
            c.on_end_acks(now, in_flight, app_limited, largest);
        }
    }

    fn on_congestion_event(&mut self, now: Instant, sent: Instant, persistent: bool, is_ecn: bool, lost_bytes: u64, largest_lost_pn: u64) {
        match &mut self.cubic {
            Some(c) => c.on_congestion_event(now, sent, persistent, is_ecn, lost_bytes, largest_lost_pn),
            None => self.grzeczny.zgubiono(lost_bytes, persistent),
        }
    }

    fn on_packet_lost(&mut self, lost_bytes: u16, pn: u64, now: Instant) {
        if let Some(c) = &mut self.cubic {
            c.on_packet_lost(lost_bytes, pn, now);
        }
    }

    fn on_spurious_congestion_event(&mut self) {
        if let Some(c) = &mut self.cubic {
            c.on_spurious_congestion_event();
        }
    }

    fn on_mtu_update(&mut self, new_mtu: u16) {
        self.mtu = new_mtu;
        self.grzeczny.mtu(new_mtu);
        if let Some(c) = &mut self.cubic {
            c.on_mtu_update(new_mtu);
        }
    }

    fn on_ack_frequency_update(&mut self, ack_eliciting_threshold: u64, requested_max_ack_delay: Duration) {
        if let Some(c) = &mut self.cubic {
            c.on_ack_frequency_update(ack_eliciting_threshold, requested_max_ack_delay);
        }
    }

    fn window(&self) -> u64 {
        self.cubic.as_ref().map_or_else(|| self.grzeczny.okno(), |c| c.window())
    }

    fn metrics(&self) -> ControllerMetrics {
        if let Some(c) = &self.cubic {
            return c.metrics();
        }
        let mut m = ControllerMetrics::default();
        m.congestion_window = self.window();
        // Gdy podamy tempo, biblioteka trzyma się tylko jego, więc okno musi się w nim zmieścić, razem z zapasem.
        m.pacing_rate = self.pokretlo.limit().map(|limit| {
            let srtt = self.grzeczny.srtt().as_secs_f64();
            if srtt > 0.0 { limit.min((1.25 * self.window() as f64 / srtt) as u64) } else { limit }
        });
        m
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(Self {
            pokretlo: self.pokretlo.clone(),
            grzeczny: self.grzeczny.clone(),
            cubic: self.cubic.as_ref().map(|c| c.clone_box()),
            mtu: self.mtu,
        })
    }

    fn initial_window(&self) -> u64 {
        Grzeczny::okno_startowe(self.mtu)
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

#[cfg(test)]
mod proby {
    use super::*;

    #[test]
    fn przelaczanie_przejmuje_okno_i_limit_je_scina() {
        let t = Instant::now();
        let p = Pokretlo::nowe(Predkosc::Grzeczna);
        let mut r = Arc::new(Reguly(p.clone())).build(t, 1400);
        let startowe = r.window();
        p.ustaw(Predkosc::Pelna);
        r.on_sent(t, 1400, 1);
        assert_eq!((r.window(), r.metrics().pacing_rate), (startowe, None));
        p.ustaw(Predkosc::NajwyzejMbit(8));
        r.on_sent(t, 1400, 2);
        assert_eq!(r.metrics().pacing_rate, Some(1_000_000));
        p.ustaw(Predkosc::NajwyzejMbit(0));
        r.on_sent(t, 1400, 3);
        assert_eq!(r.metrics().pacing_rate, Some(125_000));
        p.ustaw(Predkosc::Grzeczna);
        assert_eq!(r.metrics().pacing_rate, None);
    }
}
