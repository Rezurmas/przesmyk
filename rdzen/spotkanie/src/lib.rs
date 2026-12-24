//! Kod, pukanie i pierwsze spotkanie dwóch komputerów. Wszystko idzie przez „drzwi”, czyli punkt iroh,
//! który działa wyłącznie przez przekaźnik, więc nikt obcy nie poznaje naszego adresu IP.
//!
//! - [`drzwi`]: kto do kogo puka i co widzi człowiek, [`rozmowa`]: porównanie słów i wymiana kluczy.
//! - [`uzgodnienie`]: sama kryptografia, [`wiadomosci`]: co i jak idzie po łączu.
//! - [`wizytowka`]: znajdowanie komputera po kodzie, [`katalog`]: serwery, na których leżą wizytówki.
//! - [`limity`] i [`liczydlo`]: żeby obcy nie zajął komputera samym pukaniem.

mod drzwi;
mod katalog;
mod liczydlo;
mod limity;
mod rozmowa;
#[cfg(test)]
mod testy;
mod uzgodnienie;
mod wiadomosci;
mod wizytowka;

use std::{sync::Arc, time::Duration};

use iroh::{Endpoint, RelayUrl};
use wspolne::{kod::Kod, tozsamosc::Tozsamosc};

pub use drzwi::Drzwi;
pub use katalog::{Katalog, KatalogPamiec, KatalogPkarr};

/// Czasy i liczby prób. W próbach krótsze, żeby nie czekać minuty na minutę.
#[derive(Clone, Debug)]
pub struct Granice {
    pub pukanie: Duration,
    /// Ile czasu mają ludzie na porównanie słów przez telefon.
    pub porownanie: Duration,
    pub od_osoby: (u32, Duration),
    pub lacznie: (u32, Duration),
}

impl Default for Granice {
    fn default() -> Self {
        Self {
            pukanie: Duration::from_secs(60),
            porownanie: Duration::from_secs(10 * 60),
            od_osoby: (3, Duration::from_secs(10 * 60)),
            lacznie: (20, Duration::from_secs(60 * 60)),
        }
    }
}

pub struct KonfigDrzwi {
    pub punkt: Endpoint,
    pub tozsamosc: Arc<Tozsamosc>,
    pub kod: Kod,
    pub katalog: Arc<dyn Katalog>,
    /// Wszystkie znane przekaźniki. Ani zaproszenie, ani wizytówka nie mówią, przy którym czeka druga strona,
    /// więc pytamy wszystkie naraz. Obcy adres byłby pułapką na nasz adres IP.
    pub przekazniki: Vec<RelayUrl>,
    pub granice: Granice,
}
