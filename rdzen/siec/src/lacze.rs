//! Jedno połączenie z osobą, już po powitaniu.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
    },
    time::Duration,
};

use bytes::Bytes;
use iroh::{RelayUrl, TransportAddr, endpoint::Connection};
use noq::{PathId, ReadError, ReadExactError};
use wspolne::{Nr, protokol::MAX_RAMKA};

use crate::{osoba::Tor, predkosc::Pokretlo, ramka, ramka::BladRamki, strumien::Zrywany};

pub const PRIORYTET_LISTU: i32 = 100;

pub struct Lacze {
    pub id: Nr,
    pub tor: Tor,
    pub p: Connection,
    pub uruchomienie: u64,
    /// Numer podpisanego punktu, którym druga strona się tu przedstawiła.
    pub wersja: u64,
    pub proba: bool,
    pub zegar_ms: i64,
    pub pokretlo: Arc<Pokretlo>,
    /// List tędy nie dostał odpowiedzi na czas. Do pierwszej odpowiedzi listy idą od razu obiema drogami.
    pub podejrzane: AtomicBool,
}

#[derive(Debug, thiserror::Error)]
pub enum BladProby {
    #[error("druga strona nie zdołała zapisać listu")]
    Niezapisany,
    #[error("połączenie urwane")]
    Urwane,
}

impl Lacze {
    /// Droga wprost: ta, którą biblioteka teraz wysyła, a gdy żadna nie jest wybrana, jakakolwiek działająca. Biblioteka
    /// wybiera jedną na całą osobę, więc po szybkim wznowieniu to połączenie może mieć inną niż wybrana.
    pub fn wprost(&self) -> Option<PathId> {
        let drogi = self.p.paths();
        let d = drogi.iter().find(|d| d.is_selected()).or_else(|| drogi.iter().find(|d| d.is_ip()))?;
        d.is_ip().then(|| d.id())
    }

    pub fn adres_wprost(&self) -> Option<std::net::SocketAddr> {
        self.p.paths().iter().find(|d| d.is_selected()).and_then(|d| match d.remote_addr() {
            TransportAddr::Ip(a) => Some(*a),
            _ => None,
        })
    }

    /// Przez który przekaźnik idzie teraz ruch. `None`, gdy idzie wprost.
    pub fn przekaznik(&self) -> Option<RelayUrl> {
        self.p.paths().iter().find(|d| d.is_selected()).and_then(|d| match d.remote_addr() {
            TransportAddr::Relay(u) => Some(u.clone()),
            _ => None,
        })
    }

    pub fn obieg(&self) -> Duration {
        let drogi = self.p.paths();
        let d = drogi.iter().find(|d| d.is_selected()).or_else(|| drogi.iter().next());
        d.map_or(Duration::from_millis(100), |d| d.rtt())
    }

    /// Ile mniej więcej zajmie samo wysłanie tylu bajtów.
    pub fn czas_wysylki(&self, bajty: usize) -> Duration {
        let drogi = self.p.paths();
        let Some(d) = drogi.iter().find(|d| d.is_selected()) else { return Duration::ZERO };
        let obiegi = bajty as f64 / d.stats().cwnd.max(1) as f64;
        d.rtt().mul_f64(obiegi.min(1000.0))
    }

    pub fn odebranych_pakietow(&self) -> u64 {
        self.p.stats().udp_rx.datagrams
    }

    pub async fn list(&self, tresc: Bytes) -> Result<Bytes, BladProby> {
        let (s, mut r) = self.p.open_bi().await.map_err(|_| BladProby::Urwane)?;
        let mut s = Zrywany::nowy(s);
        let _ = (s.set_priority(PRIORYTET_LISTU), s.set_incremental(false));
        ramka::wyslij(&mut s, Some(ramka::LIST), tresc, MAX_RAMKA).await.map_err(|_| BladProby::Urwane)?;
        let odpowiedz = ramka::odbierz(&mut r, MAX_RAMKA).await.map_err(|e| match e {
            BladRamki::Urwany(ReadExactError::ReadError(ReadError::Reset(k))) if k == ramka::KOD_NIEZAPISANY => BladProby::Niezapisany,
            _ => BladProby::Urwane,
        })?;
        self.podejrzane.store(false, Relaxed);
        Ok(odpowiedz)
    }
}
