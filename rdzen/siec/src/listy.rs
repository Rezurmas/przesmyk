//! Doręczenie jednego listu: główną drogą, a gdy ta milczy, tą samą treścią także zapasem. Wygrywa pierwsza odpowiedź.

use std::{
    collections::HashSet,
    sync::{Arc, atomic::Ordering::Relaxed},
    time::Duration,
};

use bytes::Bytes;
use n0_future::{FuturesUnordered, StreamExt};
use tokio::time::{Instant, sleep_until, timeout_at};
use wspolne::styki::BladSieci;

use crate::{
    czasy::Czasy,
    lacze::{BladProby, Lacze},
    osoba::Osoba,
};

/// Najwolniejsze łącze, na którym duży list ma jeszcze zdążyć.
const NAJWOLNIEJ_B_S: usize = 64 << 10;

/// Po jakiej ciszy list idzie też zapasem.
pub fn kiedy_zapas(obieg: Duration, wysylka: Duration, czasy: &Czasy) -> Duration {
    czasy.zapas_po.max(obieg.mul_f64(2.5) + czasy.zapas_dodatek) + wysylka
}

async fn proba(l: Arc<Lacze>, tresc: Bytes) -> Result<Bytes, BladProby> {
    l.list(tresc).await
}

pub async fn dorecz(o: &Arc<Osoba>, tresc: Bytes) -> Result<Bytes, BladSieci> {
    o.brama.przepusc(wyslij(o, tresc)).await.unwrap_or(Err(BladSieci::PozaZasiegiem))
}

async fn wyslij(o: &Arc<Osoba>, tresc: Bytes) -> Result<Bytes, BladSieci> {
    let czasy = &o.wezel.czasy;
    let koniec = Instant::now() + czasy.list_granica + Duration::from_secs((tresc.len() / NAJWOLNIEJ_B_S) as u64);
    let mut nowe_lacze = o.nowe_lacze.subscribe();
    let mut w_toku = FuturesUnordered::new();
    let mut probowane = HashSet::new();
    let mut wyslij_przez = |l: Arc<Lacze>, w_toku: &mut FuturesUnordered<_>| {
        if probowane.insert(l.id) {
            w_toku.push(proba(l, tresc.clone()));
        }
    };

    let trasy = o.trasy();
    let mut cisza_do = None;
    match trasy.glowna {
        Some(g) => {
            let podejrzana = g.podejrzane.load(Relaxed);
            let po = if podejrzana { Duration::ZERO } else { kiedy_zapas(g.obieg(), g.czas_wysylki(tresc.len()), czasy) };
            wyslij_przez(g.clone(), &mut w_toku);
            cisza_do = Some((Instant::now() + po, g));
        }
        None => trasy.reszta.into_iter().take(1).for_each(|l| wyslij_przez(l, &mut w_toku)),
    }
    if w_toku.is_empty() {
        return Err(BladSieci::PozaZasiegiem);
    }
    loop {
        let cisza = cisza_do.as_ref().map(|(kiedy, _)| *kiedy);
        tokio::select! {
            biased;
            w = w_toku.next() => match w {
                Some(Ok(odpowiedz)) => {
                    dosluchaj(o, w_toku, koniec);
                    return Ok(odpowiedz);
                }
                Some(Err(BladProby::Niezapisany)) => return Err(BladSieci::BrakPotwierdzenia),
                // Ta droga właśnie padła, więc od razu następna, której jeszcze nie było.
                Some(Err(BladProby::Urwane)) => {
                    let t = o.trasy();
                    t.glowna.into_iter().chain(t.reszta).for_each(|l| wyslij_przez(l, &mut w_toku));
                }
                None => return Err(BladSieci::BrakPotwierdzenia),
            },
            _ = sleep_until(cisza.unwrap_or(koniec)), if cisza.is_some() => {
                if let Some((_, g)) = cisza_do.take() {
                    // Do pierwszej odpowiedzi tą drogą następne listy nie czekają już wcale.
                    g.podejrzane.store(true, Relaxed);
                }
                o.trasy().reszta.into_iter().take(2).for_each(|l| wyslij_przez(l, &mut w_toku));
            }
            Ok(()) = nowe_lacze.changed() => {
                let t = o.trasy();
                t.glowna.or(t.reszta.into_iter().next()).into_iter().for_each(|l| wyslij_przez(l, &mut w_toku));
            }
            _ = sleep_until(koniec) => return Err(BladSieci::BrakPotwierdzenia),
        }
    }
}

/// List już doszedł, ale spóźniona odpowiedź główną drogą znaczy, że ta znów działa.
fn dosluchaj<F>(o: &Arc<Osoba>, mut reszta: FuturesUnordered<F>, koniec: Instant)
where
    F: Future<Output = Result<Bytes, BladProby>> + Send + 'static,
{
    if reszta.is_empty() {
        return;
    }
    let brama = o.brama.clone();
    o.zadania.spawn(async move {
        let sluchaj = async { while reszta.next().await.is_some() {} };
        brama.przepusc(timeout_at(koniec, sluchaj)).await
    });
}

#[cfg(test)]
mod proby {
    use super::*;

    #[test]
    fn zapas_po_150_ms_a_na_wolnej_trasie_pozniej() {
        let ms = Duration::from_millis;
        let c = Czasy::default();
        assert_eq!(kiedy_zapas(ms(20), ms(0), &c), ms(150));
        assert_eq!(kiedy_zapas(ms(100), ms(0), &c), ms(300));
        assert_eq!(kiedy_zapas(ms(20), ms(700), &c), ms(850), "wysyłanie dużego listu to nie cisza");
    }
}
