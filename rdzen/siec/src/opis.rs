//! „Stan łącza” w kilku zdaniach. Trafia też do dziennika, więc nie ma tu żadnego adresu IP.

use std::sync::{
    Mutex,
    atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
};

use iroh::{RelayUrl, unstable_net_report::NetReport};

use crate::wezel::Wezel;

/// Liczniki tego, co się zmieniało. Same adresy zostają w pamięci i nigdzie nie wychodzą.
#[derive(Default)]
pub struct Zmiany {
    pub przekaznik: AtomicU32,
    pub adres: AtomicU32,
    pub port: AtomicU32,
    pub zapora: AtomicBool,
    siec: Mutex<Siec>,
}

#[derive(Default, Clone)]
struct Siec {
    v4: Option<std::net::SocketAddrV4>,
    v6: Option<std::net::SocketAddrV6>,
    udp: (bool, bool),
    zmienny_port: Option<bool>,
}

impl Zmiany {
    fn siec(&self) -> Siec {
        self.siec.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Prawda, gdy zmienił się nasz adres w internecie, czyli jesteśmy w innej sieci. Sam port trudny router zmienia
    /// ciągle, więc to nie powód, żeby dzwonić od nowa.
    pub fn zapisz(&self, r: &NetReport) -> bool {
        let mut s = self.siec.lock().unwrap_or_else(|e| e.into_inner());
        s.udp = (r.udp_v4, r.udp_v6);
        s.zmienny_port = r.mapping_varies_by_dest().or(s.zmienny_port);
        let mut zmiana = false;
        if let Some(nowy) = r.global_v4
            && let Some(stary) = s.v4.replace(nowy)
        {
            let (adres, port) = (stary.ip() != nowy.ip(), stary.port() != nowy.port());
            self.adres.fetch_add(adres.into(), Relaxed);
            self.port.fetch_add((port && !adres).into(), Relaxed);
            zmiana |= adres;
        }
        if let Some(nowy) = r.global_v6
            && let Some(stary) = s.v6.replace(nowy)
        {
            let adres = stary.ip() != nowy.ip();
            self.adres.fetch_add(adres.into(), Relaxed);
            zmiana |= adres;
        }
        zmiana
    }
}

/// Własny przekaźnik ktoś mógł podać samym adresem IP.
fn nazwa(url: &RelayUrl) -> &str {
    url.domain().unwrap_or("podany samym adresem")
}

fn ile_razy(co: &str, ile: u32) -> String {
    match ile {
        0 => format!("{co}: bez zmian od startu"),
        n => format!("{co}: zmienił się, licznik {n}"),
    }
}

pub fn opis(w: &Wezel) -> Vec<String> {
    let p = w.przekaznik();
    let czas = p.czasy.get(&p.url).map_or("nie odpowiada na pomiar".into(), |ms| format!("{ms} ms"));
    let s = w.zmiany.siec();
    let jest = |x: bool| if x { "działa" } else { "nie działa" };
    let mut wynik = vec![
        format!("Przekaźnik: {}, {czas}", nazwa(&p.url)),
        format!("Przekaźniki, które odpowiadają: {} z {}", p.czasy.len(), w.lista.adresy().len()),
        ile_razy("Wybrany przekaźnik", w.zmiany.przekaznik.load(Relaxed)),
        format!("Port UDP: {}", w.punkty.port),
        format!("UDP przez IPv4: {}, przez IPv6: {}", jest(s.udp.0), jest(s.udp.1)),
        match s.zmienny_port {
            Some(true) => "Router: dla każdego połączenia inny port, droga wprost jest trudniejsza".into(),
            Some(false) => "Router: stały port, droga wprost jest łatwiejsza".into(),
            None => "Router: jeszcze nie wiadomo, jak przydziela porty".into(),
        },
        ile_razy("Nasz adres w internecie", w.zmiany.adres.load(Relaxed)),
        ile_razy("Nasz port widziany z internetu", w.zmiany.port.load(Relaxed)),
        format!("Port otwarty przez router: {}", if w.router.otwarty() { "tak" } else { "nie" }),
    ];
    if w.zmiany.zapora.load(Relaxed) {
        wynik.push("Zapora Windows: ma regułę, która blokuje ten program".into());
    }
    if let (_, Some(co)) = w.przeszkoda() {
        wynik.push(format!("Drogę wprost po naszej stronie utrudnia: {co:?}"));
    }
    wynik.extend(w.wszyscy().iter().map(|o| o.opis()));
    wynik
}
