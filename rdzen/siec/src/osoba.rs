//! Wszystko o jednej osobie: jej punkty, żywe połączenia i to, które z nich jest główne.
//!
//! Stan zmienia się tylko pod jedną blokadą i nigdy przez nią nie czekamy na sieć. Osoba usunięta albo wstrzymana
//! nie wraca do życia: po wznowieniu powstaje nowa. To, co dzieje się z upływem czasu, robi [`opiekun`].

mod opiekun;

use std::{
    collections::HashMap,
    net::SocketAddr,
    sync::{Arc, Mutex, MutexGuard, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};

use iroh::{RelayUrl, endpoint::Connection};
pub use opiekun::Telefon;
use tokio::{
    sync::{Notify, Semaphore, watch},
    task::AbortHandle,
};
use tokio_util::task::TaskTracker;
use wspolne::{
    Klucz, Nr,
    styki::{Predkosc, Przeszkoda, PunktZnany, StanLacza, ZdarzenieSieci, Znajomy},
    tozsamosc::PunktPodpisany,
};

use crate::{
    brama::Brama,
    dzwonienie::Rytm,
    lacze::Lacze,
    powitanie::Powitanie,
    predkosc::Pokretlo,
    przekazniki, ramka,
    sterowanie::{self, Sterowanie},
    transport,
    wezel::Wezel,
    wybor::{Cechy, Decyzja, Wybor},
};

/// Więcej połączeń naraz jedna osoba nie potrzebuje, a pamięć na nie jest nasza.
const LACZY_NA_TOR: usize = 8;
const ADRESOW: usize = 4;
const LISTOW_NARAZ: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tor {
    /// Droga wprost albo przekaźnik, niesie wszystko.
    Dom,
    /// Tylko przekaźnik, tylko listy.
    Zapas,
}

pub struct Osoba {
    pub klucz: Klucz,
    pub wezel: Arc<Wezel>,
    pub brama: Arc<Brama>,
    pub zadania: TaskTracker,
    /// Rośnie, gdy dochodzi nowe połączenie. Czekający list idzie nim od razu.
    pub nowe_lacze: watch::Sender<u64>,
    pub miejsca: Semaphore,
    /// Kiedy zapas listów tej osoby znów będzie pełny, liczone jak [`Wezel::teraz`]. Czekający trzyma blokadę, więc
    /// listy wchodzą po kolei, a porzucony niczego nie zabiera.
    zapas_listow: tokio::sync::Mutex<Duration>,
    pub miejsca_plikow: Arc<Semaphore>,
    /// Budzi opiekuna przed czasem.
    pub budzik: Notify,
    stan: Mutex<Stan>,
}

struct Stan {
    zamknieta: bool,
    dom: PunktZnany,
    drzwi: PunktZnany,
    przekaznik: Option<RelayUrl>,
    przekaznik_nr: u64,
    czasy: HashMap<RelayUrl, u32>,
    przeszkoda: Option<Przeszkoda>,
    przeszkoda_nr: u64,
    predkosc: Predkosc,
    /// Adresy, spod których ostatnio działała droga wprost. Tylko w pamięci.
    adresy: Vec<SocketAddr>,
    tor_dom: TorStan,
    tor_zapas: TorStan,
    zgloszony: StanLacza,
    zgloszony_kiedy: Instant,
    /// Kiedy trwające połączenie ostatnio zgłosiło, że zaczęło albo przestało iść wprost.
    wprost_kiedy: Option<Instant>,
    /// Punkty, o których silnik jeszcze nie wie, a niżej to, co już wie o reszcie. Oddaje mu to [`Osoba::zglos_zmiany`].
    nowe_punkty: (Option<PunktZnany>, Option<PunktZnany>),
    zgloszony_przekaznik: Option<RelayUrl>,
    adres_kiedy: Option<Instant>,
    zgloszona_przeszkoda: Option<Przeszkoda>,
    przeszkoda_kiedy: Option<Instant>,
    ostatni_takt: Instant,
    ostatnia_pora: Instant,
    ostatnie_przenosiny: Option<Instant>,
}

struct TorStan {
    wybor: Wybor,
    lacza: HashMap<Nr, Wpis>,
    rytm: Rytm,
    dzwoni: Option<AbortHandle>,
}

struct Wpis {
    l: Arc<Lacze>,
    od: Instant,
    pakiety: u64,
    cisza: Duration,
    zapytane: bool,
    proba_trwa: bool,
    /// Numer przeszkody, o której to połączenie już powiedziało.
    przeszkoda_nr: u64,
}

/// Którędy może iść list.
#[derive(Default)]
pub struct Trasy {
    pub glowna: Option<Arc<Lacze>>,
    pub reszta: Vec<Arc<Lacze>>,
}

impl Stan {
    fn tor(&mut self, tor: Tor) -> &mut TorStan {
        match tor {
            Tor::Dom => &mut self.tor_dom,
            Tor::Zapas => &mut self.tor_zapas,
        }
    }

    fn wpuszcza(&mut self, w: &Powitanie, tor: Tor) -> bool {
        !self.zamknieta && pasuje(&self.dom, &w.dom) && pasuje(&self.drzwi, &w.drzwi) && !self.tor(tor).lacza.contains_key(&w.polaczenie)
    }
}

impl TorStan {
    fn nowy(decyduje: bool) -> Self {
        Self { wybor: Wybor::nowy(decyduje), lacza: HashMap::new(), rytm: Rytm::nowy(), dzwoni: None }
    }

    fn glowne(&self) -> Option<&Arc<Lacze>> {
        self.wybor.glowne().and_then(|id| self.lacza.get(&id)).map(|w| &w.l)
    }

    fn dzwoni(&self) -> bool {
        self.dzwoni.as_ref().is_some_and(|d| !d.is_finished())
    }

    fn odloz(&mut self) {
        if let Some(d) = self.dzwoni.take() {
            d.abort();
        }
    }
}

impl Osoba {
    pub fn nowa(wezel: &Arc<Wezel>, z: &Znajomy) -> Arc<Self> {
        let decyduje = wezel.ja.bajty() < z.klucz.bajty();
        let teraz = Instant::now();
        // Ten adres kiedyś przyszedł z sieci, a dopiero potem trafił do bazy.
        let przekaznik = z.przekaznik.as_deref().and_then(|u| przekazniki::od_znajomego(u, &wezel.lista));
        let o = Arc::new(Self {
            klucz: z.klucz,
            wezel: wezel.clone(),
            brama: Arc::default(),
            zadania: TaskTracker::new(),
            nowe_lacze: watch::Sender::new(0),
            miejsca: Semaphore::new(LISTOW_NARAZ),
            zapas_listow: Default::default(),
            miejsca_plikow: Arc::new(Semaphore::new(transport::PLIKOW_NARAZ)),
            budzik: Notify::new(),
            stan: Mutex::new(Stan {
                zamknieta: false,
                dom: z.dom,
                drzwi: z.drzwi,
                przekaznik: przekaznik.clone(),
                przekaznik_nr: 0,
                czasy: HashMap::new(),
                przeszkoda: None,
                przeszkoda_nr: 0,
                predkosc: wezel.predkosc(&z.klucz),
                adresy: vec![],
                tor_dom: TorStan::nowy(decyduje),
                tor_zapas: TorStan::nowy(decyduje),
                zgloszony: StanLacza::Poza,
                zgloszony_kiedy: teraz,
                wprost_kiedy: None,
                nowe_punkty: (None, None),
                zgloszony_przekaznik: przekaznik,
                adres_kiedy: None,
                zgloszona_przeszkoda: None,
                przeszkoda_kiedy: None,
                ostatni_takt: teraz,
                ostatnia_pora: teraz,
                ostatnie_przenosiny: None,
            }),
        });
        o.zadania.spawn(o.clone().opiekun());
        o
    }

    fn stan(&self) -> MutexGuard<'_, Stan> {
        self.stan.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Nowsza lista znajomych od silnika. To, co w międzyczasie przyniosła sieć, może być świeższe, więc wygrywa numer.
    pub fn odswiez(&self, z: &Znajomy) {
        let mut stan = self.stan();
        self.punkty(&mut stan, z.dom, z.drzwi);
        if stan.przekaznik.is_none() {
            stan.przekaznik = z.przekaznik.as_deref().and_then(|u| przekazniki::od_znajomego(u, &self.wezel.lista));
            stan.zgloszony_przekaznik = stan.przekaznik.clone();
        }
    }

    /// Zapamiętuje nowsze punkty i zamyka połączenia ze starymi. Oddaje to, co się zmieniło.
    fn punkty(&self, stan: &mut Stan, dom: PunktZnany, drzwi: PunktZnany) -> (Option<PunktZnany>, Option<PunktZnany>) {
        let mut zmiana = (None, None);
        for (tor, nowy) in [(Tor::Dom, dom), (Tor::Zapas, drzwi)] {
            let znany = if tor == Tor::Dom { &mut stan.dom } else { &mut stan.drzwi };
            if nowy.wersja <= znany.wersja {
                continue;
            }
            *znany = nowy;
            *(if tor == Tor::Dom { &mut zmiana.0 } else { &mut zmiana.1 }) = Some(nowy);
            let t = stan.tor(tor);
            t.odloz();
            let stare: Vec<_> = t.lacza.values().filter(|w| w.l.wersja < nowy.wersja).map(|w| w.l.clone()).collect();
            for l in stare {
                l.p.close(ramka::KOD_ZBEDNE, b"");
                self.usun(stan, tor, l.id);
            }
        }
        zmiana
    }

    /// Czy z tym powitaniem można wejść. Pytamy przed odpowiedzią, bo odmowa ma wyglądać tak samo jak u nieznanego.
    pub fn wpuszcza(&self, w: &Powitanie, tor: Tor) -> bool {
        self.stan().wpuszcza(w, tor)
    }

    /// Powitanie przeszło sprawdzenie podpisów. Tu zapada decyzja, czy ta osoba jest nadal na liście i czy pokazała
    /// aktualny punkt, a gdy tak, połączenie od razu wchodzi do gry.
    pub fn przyjmij(self: &Arc<Self>, p: &Connection, w: Powitanie, tor: Tor, pokretlo: Arc<Pokretlo>) -> Option<Arc<Lacze>> {
        let mut stan = self.stan();
        if !stan.wpuszcza(&w, tor) {
            return None;
        }
        let (dom, drzwi) = self.punkty(&mut stan, (&w.dom).into(), (&w.drzwi).into());
        stan.nowe_punkty = (dom.or(stan.nowe_punkty.0), drzwi.or(stan.nowe_punkty.1));
        if let Some(url) = w.przekaznik.as_deref().and_then(|u| przekazniki::od_znajomego(u, &self.wezel.lista)) {
            stan.przekaznik = Some(url);
        }
        self.zglos_zmiany(&mut stan, false);
        pokretlo.ustaw(stan.predkosc);
        transport::odkrec(p);
        let mut l = Lacze {
            id: w.polaczenie,
            tor,
            p: p.clone(),
            uruchomienie: w.uruchomienie,
            wersja: if tor == Tor::Dom { w.dom.wersja } else { w.drzwi.wersja },
            proba: w.proba,
            zegar_ms: 0,
            pokretlo,
            podejrzane: false.into(),
        };
        l.zegar_ms = w.roznica_zegarow(l.obieg());
        let l = Arc::new(l);
        self.zrob_miejsce(&mut stan, tor);
        stan.czasy = przekazniki::czasy_od_znajomego(w.czasy, &self.wezel.lista);
        let cechy = Cechy { uruchomienie: l.uruchomienie, wprost: l.wprost().is_some(), proba: l.proba };
        let wpis = Wpis {
            l: l.clone(),
            od: Instant::now(),
            pakiety: l.odebranych_pakietow(),
            cisza: Duration::ZERO,
            zapytane: false,
            proba_trwa: l.proba,
            przeszkoda_nr: 0,
        };
        let t = stan.tor(tor);
        t.lacza.insert(l.id, wpis);
        let decyzje = t.wybor.doszlo(l.id, cechy);
        self.wykonaj(&mut stan, tor, decyzje);
        // Osoba właśnie jest przy komputerze, więc drugi tor też nie czeka na swoją kolej.
        let teraz = self.wezel.teraz();
        let drugi = stan.tor(if tor == Tor::Dom { Tor::Zapas } else { Tor::Dom });
        if drugi.lacza.is_empty() && drugi.rytm.proby() > 1 {
            drugi.rytm.od_nowa(teraz);
        }
        tracing::debug!(osoba = %self.klucz.krotko(), ?tor, polaczenie = %l.id.krotko(), "nowe połączenie");
        self.zadania.spawn(self.clone().obsluguj(l.clone()));
        self.zglos_stan(&mut stan, false);
        drop(stan);
        self.nowe_lacze.send_modify(|n| *n += 1);
        self.budzik.notify_one();
        self.wezel.przekazniki_od_nowa.notify_one();
        Some(l)
    }

    fn zrob_miejsce(&self, stan: &mut Stan, tor: Tor) {
        let t = stan.tor(tor);
        if t.lacza.len() < LACZY_NA_TOR {
            return;
        }
        let glowne = t.wybor.glowne();
        if let Some(l) = t.lacza.values().filter(|w| Some(w.l.id) != glowne).min_by_key(|w| w.od).map(|w| w.l.clone()) {
            l.p.close(ramka::KOD_ZBEDNE, b"");
            self.usun(stan, tor, l.id);
        }
    }

    fn wykonaj(&self, stan: &mut Stan, tor: Tor, decyzje: Vec<Decyzja>) {
        for d in decyzje {
            match d {
                Decyzja::Oglos { id, kolejny } => {
                    if let Some(w) = stan.tor(tor).lacza.get(&id) {
                        self.wyslij(w.l.clone(), Sterowanie::Glowne { kolejny });
                    }
                }
                Decyzja::Zamknij { id } => {
                    if let Some(w) = stan.tor(tor).lacza.remove(&id) {
                        w.l.p.close(ramka::KOD_ZBEDNE, b"");
                    }
                }
            }
        }
    }

    fn wyslij(&self, l: Arc<Lacze>, co: Sterowanie) {
        let brama = self.brama.clone();
        self.zadania.spawn(async move { brama.przepusc(sterowanie::wyslij(&l.p, &co)).await });
    }

    fn usun(&self, stan: &mut Stan, tor: Tor, id: Nr) {
        let t = stan.tor(tor);
        t.lacza.remove(&id);
        let decyzje = t.wybor.padlo(id);
        self.wykonaj(stan, tor, decyzje);
        self.zglos_stan(stan, false);
    }

    pub fn padlo(&self, l: &Lacze) {
        self.usun(&mut self.stan(), l.tor, l.id);
        self.budzik.notify_one();
    }

    pub fn drogi_zmienione(&self, l: &Lacze) {
        let wprost = l.wprost().is_some();
        let mut stan = self.stan();
        if let Some(a) = l.adres_wprost() {
            stan.adresy.retain(|x| *x != a);
            stan.adresy.insert(0, a);
            stan.adresy.truncate(ADRESOW);
        }
        let decyzje = stan.tor(l.tor).wybor.wprost(l.id, wprost);
        self.wykonaj(&mut stan, l.tor, decyzje);
        self.zglos_stan(&mut stan, false);
        drop(stan);
        self.budzik.notify_one();
    }

    pub fn sterowanie(&self, l: &Lacze, co: Sterowanie) {
        let mut stan = self.stan();
        match co {
            Sterowanie::Glowne { kolejny } => {
                let decyzje = stan.tor(l.tor).wybor.ogloszenie(l.id, kolejny);
                self.wykonaj(&mut stan, l.tor, decyzje);
                self.zglos_stan(&mut stan, false);
            }
            Sterowanie::Przekaznik { kolejny, url, czasy } if kolejny > stan.przekaznik_nr => {
                stan.przekaznik_nr = kolejny;
                stan.czasy = przekazniki::czasy_od_znajomego(czasy, &self.wezel.lista);
                if let Some(url) = przekazniki::od_znajomego(&url, &self.wezel.lista) {
                    stan.przekaznik = Some(url);
                    self.zglos_zmiany(&mut stan, false);
                }
                self.wezel.przekazniki_od_nowa.notify_one();
            }
            Sterowanie::Przeszkoda { kolejny, jaka } if kolejny > stan.przeszkoda_nr => {
                (stan.przeszkoda_nr, stan.przeszkoda) = (kolejny, jaka);
                self.zglos_zmiany(&mut stan, false);
            }
            Sterowanie::Przekaznik { .. } | Sterowanie::Przeszkoda { .. } | Sterowanie::Puls | Sterowanie::Nieznane => {}
        }
    }

    /// Mówi osobie, przy którym przekaźniku teraz czekamy.
    pub fn powiedz(&self, co: &Sterowanie) {
        let stan = self.stan();
        if let Some(l) = stan.tor_dom.glowne().or(stan.tor_zapas.glowne()) {
            self.wyslij(l.clone(), co.clone());
        }
    }

    pub fn czasy_do_przekaznikow(&self) -> HashMap<RelayUrl, u32> {
        self.stan().czasy.clone()
    }

    pub fn polaczona(&self) -> bool {
        self.stan().zgloszony != StanLacza::Poza
    }

    pub fn trasy(&self) -> Trasy {
        let stan = self.stan();
        let glowna = stan.tor_dom.glowne().cloned();
        let mut inne: Vec<_> = stan.tor_dom.lacza.values().filter(|w| Some(w.l.id) != glowna.as_ref().map(|g| g.id)).collect();
        inne.sort_by_key(|w| std::cmp::Reverse(w.od));
        let reszta = stan.tor_zapas.glowne().into_iter().chain(inne.into_iter().map(|w| &w.l)).cloned().collect();
        Trasy { glowna, reszta }
    }

    pub fn predkosc(&self, p: Predkosc) {
        let mut stan = self.stan();
        stan.predkosc = p;
        for w in stan.tor_dom.lacza.values().chain(stan.tor_zapas.lacza.values()) {
            w.l.pokretlo.ustaw(p);
        }
    }

    pub fn ruch(&self) {
        let teraz = self.wezel.teraz();
        self.stan().tor_dom.rytm.ruch(teraz, &self.wezel.czasy);
    }

    /// Sieć się zmieniła: dzwoń od nowa gęsto.
    pub fn gesto(&self) {
        self.dzwon_od_nowa(&mut self.stan());
    }

    fn dzwon_od_nowa(&self, stan: &mut Stan) {
        let teraz = self.wezel.teraz();
        for tor in [Tor::Dom, Tor::Zapas] {
            stan.tor(tor).rytm.od_nowa(teraz);
        }
        self.budzik.notify_one();
    }

    /// Znajomy może przysłać tysiące zmian na sekundę, a jedyny wątek silnika każdy adres zapisuje na dysk. Pierwsza po
    /// ciszy idzie od razu, a z następnych tylko ostatnia, gdy przyjdzie pora: pilnuje jej też takt opiekuna.
    fn zglos_zmiany(&self, stan: &mut Stan, nie_czekaj: bool) {
        let pora = |ostatnio: Option<Instant>| nie_czekaj || ostatnio.is_none_or(|o| o.elapsed() >= self.wezel.czasy.zmiany_co);
        let nowy = stan.przekaznik.as_ref().filter(|_| stan.przekaznik != stan.zgloszony_przekaznik).map(|u| u.to_string());
        if (nowy.is_some() || stan.nowe_punkty != (None, None)) && pora(stan.adres_kiedy) {
            (stan.adres_kiedy, stan.zgloszony_przekaznik) = (Some(Instant::now()), stan.przekaznik.clone());
            let (dom, drzwi) = std::mem::take(&mut stan.nowe_punkty);
            self.wezel.zglos(ZdarzenieSieci::Adres { kto: self.klucz, dom, drzwi, przekaznik: nowy });
        }
        if stan.przeszkoda != stan.zgloszona_przeszkoda && pora(stan.przeszkoda_kiedy) {
            (stan.przeszkoda_kiedy, stan.zgloszona_przeszkoda) = (Some(Instant::now()), stan.przeszkoda);
            self.wezel.zglos(ZdarzenieSieci::Przeszkoda { kto: Some(self.klucz), co: stan.przeszkoda });
            if stan.przeszkoda.is_none() {
                self.dzwon_od_nowa(stan);
            }
        }
    }

    /// Czeka, aż ta osoba może oddać następny list. Należy do osoby, więc nowe połączenie nie daje nowego zapasu.
    pub async fn miejsce_na_list(&self) {
        let c = &self.wezel.czasy;
        let mut pelny = self.zapas_listow.lock().await;
        let czekaj = pelny.saturating_sub(self.wezel.teraz()).saturating_sub(c.list_co * c.listow_od_reki.saturating_sub(1));
        if !czekaj.is_zero() {
            tokio::time::sleep(czekaj).await;
        }
        *pelny = (*pelny).max(self.wezel.teraz()) + c.list_co;
    }

    /// Komputer się obudził. Telefon w toku dzwoni pod starą siecią, a stare połączenia mają chwilę na znak życia.
    pub fn obudz(self: &Arc<Self>) {
        let mut stan = self.stan();
        for tor in [Tor::Dom, Tor::Zapas] {
            let t = stan.tor(tor);
            t.odloz();
            for w in t.lacza.values() {
                w.l.podejrzane.store(true, Relaxed);
                self.zadania.spawn(self.clone().sprawdz(w.l.clone()));
            }
        }
        drop(stan);
        self.gesto();
    }

    /// Liczy się tylko odpowiedź na nasze pytanie, bo sam pakiet mógł czekać w systemie jeszcze sprzed snu.
    async fn sprawdz(self: Arc<Self>, l: Arc<Lacze>) {
        let pytanie = tokio::time::timeout(self.wezel.czasy.cisza_po_obudzeniu, sterowanie::wyslij(&l.p, &Sterowanie::Puls));
        match self.brama.przepusc(pytanie).await {
            Some(Ok(true)) => l.podejrzane.store(false, Relaxed),
            Some(_) => {
                tracing::debug!(osoba = %self.klucz.krotko(), tor = ?l.tor, "połączenie nie przetrwało snu");
                l.p.close(ramka::KOD_PRZERWANE, b"");
                self.padlo(&l);
            }
            None => {}
        }
    }

    /// Zamyka wszystko od razu, bez czekania. Potem trzeba jeszcze poczekać na [`Brama::pusto`].
    pub fn zamknij(&self, kod: noq::VarInt) {
        let mut stan = self.stan();
        stan.zamknieta = true;
        self.brama.zamknij();
        for tor in [Tor::Dom, Tor::Zapas] {
            let t = stan.tor(tor);
            t.odloz();
            for (_, w) in t.lacza.drain() {
                w.l.p.close(kod, b"");
            }
        }
        if stan.zgloszony != StanLacza::Poza {
            stan.zgloszony = StanLacza::Poza;
            self.wezel.zglos(ZdarzenieSieci::Lacznosc { kto: self.klucz, stan: StanLacza::Poza });
        }
        stan.przeszkoda = None;
        self.zglos_zmiany(&mut stan, true);
        self.zadania.close();
    }

    /// Połączenie i zerwanie zgłasza od razu, a samo opóźnienie rzadko i tylko wtedy, gdy zmieniło się wyraźnie. Drogą
    /// trwającego połączenia znajomy może przeskakiwać bez końca, więc następna zmiana czeka na swoją porę i takt opiekuna.
    fn zglos_stan(&self, stan: &mut Stan, takze_opoznienie: bool) {
        let nowy = match stan.tor_dom.glowne().or(stan.tor_zapas.glowne()) {
            Some(l) => StanLacza::Polaczono {
                wprost: l.wprost().is_some(),
                ms: u32::try_from(l.obieg().as_millis()).unwrap_or(u32::MAX),
                zegar_ms: l.zegar_ms,
            },
            None => StanLacza::Poza,
        };
        let zmiana = match (stan.zgloszony, nowy) {
            (StanLacza::Poza, StanLacza::Poza) => false,
            (StanLacza::Polaczono { wprost: a, ms, zegar_ms }, StanLacza::Polaczono { wprost: b, ms: ms2, zegar_ms: z2 }) => {
                let wyrazna = ms.abs_diff(ms2) > (ms / 5).max(5) || zegar_ms.abs_diff(z2) > 50;
                if a != b {
                    let pora = stan.wprost_kiedy.is_none_or(|o| o.elapsed() >= self.wezel.czasy.zmiany_co);
                    if pora {
                        stan.wprost_kiedy = Some(Instant::now());
                    }
                    pora
                } else {
                    takze_opoznienie && wyrazna && stan.zgloszony_kiedy.elapsed() >= self.wezel.czasy.opoznienie_co
                }
            }
            _ => true,
        };
        if zmiana && !stan.zamknieta {
            (stan.zgloszony, stan.zgloszony_kiedy) = (nowy, Instant::now());
            self.wezel.zglos(ZdarzenieSieci::Lacznosc { kto: self.klucz, stan: nowy });
        }
    }

    pub fn opis(&self) -> String {
        let stan = self.stan();
        let jak = match stan.zgloszony {
            StanLacza::Poza => "poza zasięgiem".into(),
            StanLacza::Polaczono { wprost: true, ms, .. } => format!("wprost, {ms} ms"),
            StanLacza::Polaczono { ms, .. } => format!("przez przekaźnik, {ms} ms"),
        };
        let zapas = if stan.tor_zapas.glowne().is_some() { "zapas jest" } else { "zapasu nie ma" };
        format!("Osoba {}: {jak}, {zapas}", self.klucz.krotko())
    }

    #[cfg(test)]
    pub fn glowne(&self, tor: Tor) -> Option<Arc<Lacze>> {
        self.stan().tor(tor).glowne().cloned()
    }

    /// Przekaźniki tej osoby z pominięciem filtra, bo przekaźnik w próbie stoi na pętli.
    #[cfg(test)]
    pub fn udawaj_przekazniki(&self, przekaznik: Option<RelayUrl>, czasy: HashMap<RelayUrl, u32>) {
        let mut stan = self.stan();
        (stan.przekaznik, stan.czasy) = (przekaznik, czasy);
    }

    #[cfg(test)]
    pub fn lacza(&self, tor: Tor) -> (Option<Nr>, Vec<Nr>) {
        let mut stan = self.stan();
        let t = stan.tor(tor);
        (t.wybor.glowne(), t.lacza.keys().copied().collect())
    }
}

/// Starszego punktu nie przyjmujemy nawet z dobrym podpisem, a pod tym samym numerem musi stać ten sam.
fn pasuje(znany: &PunktZnany, pokazany: &PunktPodpisany) -> bool {
    pokazany.wersja > znany.wersja || (pokazany.wersja == znany.wersja && pokazany.punkt == znany.punkt)
}
