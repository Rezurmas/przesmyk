//! Pierwszy strumień każdego połączenia: obie strony mówią, kim są, zanim cokolwiek trafi do programu.
//!
//! Każda odmowa wygląda z zewnątrz tak samo, więc wstrzymana osoba widzi to, co nieznana.

use std::time::Duration;

use bytes::Bytes;
use iroh::endpoint::Connection;
use serde::{Deserialize, Serialize};
use tokio::time::timeout;
use wspolne::{
    Klucz, Nr,
    protokol::PROTOKOL,
    teraz_ms,
    tozsamosc::{Punkt, PunktPodpisany, Tozsamosc},
};

use crate::{osoba::Tor, ramka, strumien::Zrywany};

const GRANICA: usize = 32 << 10;
const STO_LAT_MS: i64 = 36_500 * wspolne::DOBA_MS;

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Powitanie {
    pub protokol: u16,
    pub dom: PunktPodpisany,
    pub drzwi: PunktPodpisany,
    /// Chwila startu programu. Większa liczba to nowsze uruchomienie.
    pub uruchomienie: u64,
    /// Wspólny numer połączenia, nadaje go dzwoniący.
    pub polaczenie: Nr,
    pub proba: bool,
    pub przekaznik: Option<String>,
    /// Czasy do przekaźników w milisekundach.
    pub czasy: Vec<(String, u32)>,
    pub zegar: i64,
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum Odmowa {
    #[error("nieznany protokół")]
    Protokol,
    #[error("zły podpis punktu")]
    Podpis,
    #[error("punkt nie zgadza się z połączeniem")]
    Punkt,
}

impl Powitanie {
    pub fn nasze(
        t: &Tozsamosc,
        uruchomienie: u64,
        polaczenie: Nr,
        proba: bool,
        przekaznik: Option<String>,
        czasy: Vec<(String, u32)>,
    ) -> Self {
        let zegar = teraz_ms();
        Self {
            protokol: PROTOKOL,
            dom: t.podpisz_punkt(Punkt::Dom, zegar),
            drzwi: t.podpisz_punkt(Punkt::Drzwi, zegar),
            uruchomienie,
            polaczenie,
            proba,
            przekaznik,
            czasy,
            zegar,
        }
    }

    /// Wszystko, co da się sprawdzić bez listy znajomych. Klucz, który to oddaje, naprawdę stoi za tym połączeniem.
    pub fn sprawdz(&self, tor: Tor, rozmowca: Klucz, teraz: i64) -> Result<Klucz, Odmowa> {
        if self.protokol == 0 {
            return Err(Odmowa::Protokol);
        }
        for (p, ktory) in [(&self.dom, Punkt::Dom), (&self.drzwi, Punkt::Drzwi)] {
            if p.ktory != ktory || p.klucz != self.dom.klucz {
                return Err(Odmowa::Punkt);
            }
            p.sprawdz(teraz).map_err(|_| Odmowa::Podpis)?;
        }
        let uzyty = match tor {
            Tor::Dom => &self.dom,
            Tor::Zapas => &self.drzwi,
        };
        if uzyty.punkt != rozmowca {
            return Err(Odmowa::Punkt);
        }
        Ok(self.dom.klucz)
    }

    /// Zegar drugiej strony minus nasz. Liczba jest z sieci, więc nie puszczamy dalej takiej, na której ktoś się przewróci.
    pub fn roznica_zegarow(&self, obieg: Duration) -> i64 {
        let w_drodze = i64::try_from(obieg.as_millis() / 2).unwrap_or(0);
        self.zegar.saturating_add(w_drodze).saturating_sub(teraz_ms()).clamp(-STO_LAT_MS, STO_LAT_MS)
    }
}

async fn wyslij(s: &mut Zrywany, p: &Powitanie) -> anyhow::Result<()> {
    let _ = s.set_priority(100);
    ramka::wyslij(s, Some(ramka::POWITANIE), Bytes::from(serde_json::to_vec(p)?), GRANICA).await?;
    Ok(())
}

async fn odbierz(r: &mut noq::RecvStream) -> anyhow::Result<Powitanie> {
    let mut rodzaj = [0];
    r.read_exact(&mut rodzaj).await?;
    anyhow::ensure!(rodzaj[0] == ramka::POWITANIE, "strumień bez powitania");
    Ok(serde_json::from_slice(&ramka::odbierz(r, GRANICA).await?)?)
}

pub async fn dzwoniacy(p: &Connection, nasze: &Powitanie, granica: Duration) -> anyhow::Result<Powitanie> {
    timeout(granica, async {
        let (s, mut r) = p.open_bi().await?;
        wyslij(&mut Zrywany::nowy(s), nasze).await?;
        odbierz(&mut r).await
    })
    .await?
}

/// Odebrane powitanie i strumień, którym trzeba na nie odpowiedzieć.
pub async fn odbierajacy(p: &Connection, granica: Duration) -> anyhow::Result<(Powitanie, Zrywany)> {
    timeout(granica, async {
        let (s, mut r) = p.accept_bi().await?;
        let s = Zrywany::nowy(s);
        Ok((odbierz(&mut r).await?, s))
    })
    .await?
}

pub async fn odpowiedz(mut s: Zrywany, nasze: &Powitanie, granica: Duration) -> anyhow::Result<()> {
    timeout(granica, wyslij(&mut s, nasze)).await?
}

#[cfg(test)]
mod proby {
    use super::*;

    fn powitanie(t: &Tozsamosc) -> Powitanie {
        Powitanie::nasze(t, 1, Nr::losowy(), false, None, vec![])
    }

    #[test]
    fn dobre_powitanie_przechodzi_tylko_swoim_torem() {
        let t = Tozsamosc::losowa();
        let p = powitanie(&t);
        assert_eq!(p.sprawdz(Tor::Dom, t.punkt(Punkt::Dom), teraz_ms()), Ok(t.klucz()));
        assert_eq!(p.sprawdz(Tor::Zapas, t.punkt(Punkt::Drzwi), teraz_ms()), Ok(t.klucz()));
        assert_eq!(p.sprawdz(Tor::Dom, t.punkt(Punkt::Drzwi), teraz_ms()), Err(Odmowa::Punkt));
    }

    #[test]
    fn cudze_i_przerobione_podpisy_odpadaja() {
        let (t, obcy) = (Tozsamosc::losowa(), Tozsamosc::losowa());
        let dom = t.punkt(Punkt::Dom);
        // Obcy podsuwa podsłuchane podpisy, ale łączy się własnym punktem.
        assert_eq!(powitanie(&t).sprawdz(Tor::Dom, obcy.punkt(Punkt::Dom), teraz_ms()), Err(Odmowa::Punkt));
        let mut p = powitanie(&t);
        p.dom.wersja += 1;
        assert_eq!(p.sprawdz(Tor::Dom, dom, teraz_ms()), Err(Odmowa::Podpis));
        let mut p = powitanie(&t);
        p.drzwi = obcy.podpisz_punkt(Punkt::Drzwi, teraz_ms());
        assert_eq!(p.sprawdz(Tor::Dom, dom, teraz_ms()), Err(Odmowa::Punkt));
        let mut p = powitanie(&t);
        std::mem::swap(&mut p.dom, &mut p.drzwi);
        assert_eq!(p.sprawdz(Tor::Dom, t.punkt(Punkt::Drzwi), teraz_ms()), Err(Odmowa::Punkt));
        let stare = teraz_ms() + 40 * wspolne::DOBA_MS;
        assert_eq!(powitanie(&t).sprawdz(Tor::Dom, dom, stare), Err(Odmowa::Podpis));
    }
}
