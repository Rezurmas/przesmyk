//! Ile razy wolno zapukać. Same liczby, a czas podaje wołający.

use std::{
    collections::{HashMap, VecDeque},
    hash::Hash,
    time::{Duration, Instant},
};

/// Najwyżej tyle razy w każdym okresie, osobno dla każdego klucza.
pub struct Okno<K> {
    ile: usize,
    okres: Duration,
    razy: HashMap<K, VecDeque<Instant>>,
}

impl<K: Eq + Hash> Okno<K> {
    pub fn nowe((ile, okres): (u32, Duration)) -> Self {
        Self { ile: ile as usize, okres, razy: HashMap::new() }
    }

    pub fn wolno(&mut self, kto: &K, teraz: Instant) -> bool {
        let okres = self.okres;
        self.razy.retain(|_, r| {
            while r.front().is_some_and(|t| teraz.saturating_duration_since(*t) >= okres) {
                r.pop_front();
            }
            !r.is_empty()
        });
        self.razy.get(kto).is_none_or(|r| r.len() < self.ile)
    }

    pub fn zapisz(&mut self, kto: K, teraz: Instant) {
        self.razy.entry(kto).or_default().push_back(teraz);
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn okno_sie_przesuwa() {
        let min = |m: u64| Duration::from_secs(60 * m);
        let (t, mut o) = (Instant::now(), Okno::nowe((3, min(10))));
        for m in [0, 1, 2] {
            assert!(o.wolno(&'a', t + min(m)));
            o.zapisz('a', t + min(m));
        }
        assert!(!o.wolno(&'a', t + min(9)) && o.wolno(&'b', t + min(9)));
        assert!(o.wolno(&'a', t + min(10)));
        o.zapisz('a', t + min(10));
        assert!(!o.wolno(&'a', t + min(10)) && o.wolno(&'a', t + min(11)));
        o.wolno(&'b', t + min(60));
        assert!(o.razy.is_empty(), "stare wpisy nie zostają w pamięci");
    }
}
