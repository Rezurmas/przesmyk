//! Dwa punkty iroh: „dom” z drogą wprost i „drzwi”, które istnieją tylko po drugiej stronie przekaźnika.

use std::{
    net::{Ipv4Addr, Ipv6Addr, SocketAddr},
    sync::Arc,
};

use anyhow::Context;
use iroh::{
    Endpoint, RelayConfig, RelayMap, RelayMode, RelayUrl, SecretKey,
    endpoint::{BindOpts, Builder, NetReportConfig, PortmapperConfig, presets},
};
use rand::Rng;
use wspolne::{
    protokol::{ALPN_DOM, ALPN_DRZWI, ALPN_ZAPAS},
    styki::Predkosc,
    tozsamosc::{Punkt, Tozsamosc},
};

use crate::{predkosc::Pokretlo, transport};

/// Gdzie słucha „dom”.
#[derive(Clone, Debug)]
pub enum Gniazda {
    /// Wszystkie karty sieciowe albo tylko pętla, IPv4 i IPv6 na tym samym porcie, gdy się da.
    Port { port: Option<u16>, petla: bool },
    /// Dokładnie te adresy, a drugiej stronie podajemy inne. Tak próby wstawiają między komputery udawane łącze.
    #[cfg(test)]
    Dokladnie { gniazda: Vec<SocketAddr>, ogloszone: Vec<SocketAddr> },
}

pub struct Punkty {
    pub dom: Endpoint,
    pub drzwi: Endpoint,
    pub port: u16,
}

fn wspolne(t: &Tozsamosc, ktory: Punkt, alpny: &[&[u8]], przekaznik: Arc<RelayConfig>) -> Builder {
    let mut raport = NetReportConfig::default();
    raport.captive_portal_check = false;
    let mapa = RelayMap::empty();
    mapa.insert(przekaznik.url.clone(), przekaznik);
    Endpoint::builder(presets::Minimal)
        .secret_key(SecretKey::from_bytes(t.sekret(ktory)))
        .alpns(alpny.iter().map(|a| a.to_vec()).collect())
        .relay_mode(RelayMode::Custom(mapa))
        // Biblioteka domyślnie sama prosi router o otwarcie portu. U nas dopiero po kliknięciu człowieka.
        .portmapper_config(PortmapperConfig::Disabled)
        .net_report_config(raport)
        .transport_config(transport::ustawienia(Pokretlo::nowe(Predkosc::default())))
        .clear_ip_transports()
}

impl Punkty {
    pub async fn otworz(t: &Tozsamosc, gniazda: Gniazda, przekaznik: Arc<RelayConfig>) -> anyhow::Result<Self> {
        let drzwi =
            wspolne(t, Punkt::Drzwi, &[ALPN_DRZWI, ALPN_ZAPAS], przekaznik.clone()).bind().await.context("punkt przez przekaźnik")?;
        let dom = match otworz_dom(t, gniazda, przekaznik).await {
            Ok(dom) => dom,
            Err(e) => {
                drzwi.close().await;
                return Err(e);
            }
        };
        let gniazda = dom.bound_sockets();
        let port = gniazda.iter().find(|a| a.is_ipv4()).or(gniazda.first()).map_or(0, |a| a.port());
        Ok(Self { dom, drzwi, port })
    }

    /// Przenosi oba punkty na inny przekaźnik. Najpierw nowy, potem bez starego, żeby ani na chwilę nie zostać bez żadnego.
    pub async fn przenies(&self, nowy: &Arc<RelayConfig>, stary: &RelayUrl) {
        for punkt in [&self.dom, &self.drzwi] {
            punkt.insert_relay(nowy.url.clone(), nowy.clone()).await;
            if nowy.url != *stary {
                punkt.remove_relay(stary).await;
            }
        }
    }

    /// Przekaźniki, które tylko mówią, jaki mamy adres w internecie. Biblioteka trzyma się tego, przy którym czekamy,
    /// bo domem może zostać tylko adres z listy, a te stoją na niej pod zmyślonym.
    pub async fn pomocnicze(&self, lista: Vec<Arc<RelayConfig>>) {
        for i in 0..2 {
            let Ok(zmyslony) = format!("https://pomoc-{i}.invalid").parse::<RelayUrl>() else { continue };
            match lista.get(i) {
                Some(r) => drop(self.dom.insert_relay(zmyslony, r.clone()).await),
                None => drop(self.dom.remove_relay(&zmyslony).await),
            }
        }
    }

    pub async fn zamknij(&self) {
        tokio::join!(self.dom.close(), self.drzwi.close());
    }
}

async fn otworz_dom(t: &Tozsamosc, gniazda: Gniazda, przekaznik: Arc<RelayConfig>) -> anyhow::Result<Endpoint> {
    let budowa = || wspolne(t, Punkt::Dom, &[ALPN_DOM], przekaznik.clone());
    let (port, petla) = match gniazda {
        Gniazda::Port { port, petla } => (port, petla),
        #[cfg(test)]
        Gniazda::Dokladnie { gniazda, ogloszone } => {
            let mut b = budowa();
            for g in gniazda {
                b = b.bind_addr(g)?;
            }
            for o in ogloszone {
                b = b.external_addr(o);
            }
            return Ok(b.bind().await?);
        }
    };
    let (v4, v6) = if petla { (Ipv4Addr::LOCALHOST, Ipv6Addr::LOCALHOST) } else { (Ipv4Addr::UNSPECIFIED, Ipv6Addr::UNSPECIFIED) };
    let porty: Vec<u16> = {
        let mut los = rand::rng();
        port.into_iter().filter(|p| *p != 0).chain((0..5).map(|_| los.random_range(49152..=65535))).chain([0]).collect()
    };
    let mut ostatni = None;
    // Najpierw z obydwoma, a dopiero potem bez IPv6, bo na niektórych komputerach jest wyłączone.
    for v6_konieczne in [true, false] {
        for port in &porty {
            let b = budowa()
                .bind_addr(SocketAddr::from((v4, *port)))?
                .bind_addr_with_opts(SocketAddr::from((v6, *port)), BindOpts::default().set_is_required(v6_konieczne))?;
            match b.bind().await {
                Ok(e) => return Ok(e),
                Err(e) => ostatni = Some(e),
            }
        }
    }
    Err(ostatni.map_or_else(|| anyhow::anyhow!("brak portów"), anyhow::Error::from).context("nie mogę zająć żadnego portu UDP"))
}
