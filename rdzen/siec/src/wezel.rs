//! Cały ten komputer w sieci: dwa punkty, lista osób i wykonanie styku [`Siec`].

use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Mutex, MutexGuard, OnceLock,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use async_trait::async_trait;
use bytes::Bytes;
use iroh::{
    RelayUrl,
    endpoint::{Connection, Incoming},
};
use tokio::{
    sync::{Notify, Semaphore, mpsc},
    time::timeout,
};
use tokio_util::{sync::CancellationToken, task::TaskTracker};
use wspolne::{
    Klucz, Nr,
    protokol::{ALPN_DOM, ALPN_DRZWI, ALPN_ZAPAS, MAX_RAMKA},
    styki::{BladSieci, Cel, Odbiorca, Predkosc, Przeszkoda, Siec, Spotkanie, Strumien, ZdarzenieSieci, Znajomy},
    teraz_ms,
    tozsamosc::Tozsamosc,
};

use crate::{
    czasy::Czasy,
    listy,
    obcy::Obcy,
    opis::Zmiany,
    osoba::{Osoba, Tor},
    plik,
    powitanie::{self, Powitanie},
    predkosc::Pokretlo,
    przekazniki::Przekazniki,
    punkty::Punkty,
    ramka,
    router::Router,
    sterowanie::Sterowanie,
    transport,
};

/// Tyle połączeń naraz może być przed powitaniem, osobno na każdym punkcie, żeby obcy pod drzwiami nie zamknęli
/// drogi znajomym. Każde trzyma najwyżej ułamek megabajta.
const NIEPOWITANYCH: usize = 64;
/// Tylu obcych naraz trzymamy pod drzwiami przez całe pukanie i spotkanie. Następni odpadają od razu.
const OBCYCH: usize = 32;
const ZAMYKANIE: Duration = Duration::from_secs(4);

pub struct Wezel {
    pub tozsamosc: Arc<Tozsamosc>,
    pub ja: Klucz,
    /// Chwila startu, w milisekundach. Po tym druga strona poznaje, że program ruszył od nowa.
    pub uruchomienie: u64,
    start: Instant,
    /// Silnik i okna wołają nas ze zwykłych wątków, a `tokio::spawn` bez środowiska wywraca program.
    srodowisko: tokio::runtime::Handle,
    pub czasy: Czasy,
    pub petla: bool,
    pub punkty: Punkty,
    pub lista: Przekazniki,
    przekaznik: Mutex<NaszPrzekaznik>,
    pub odbiorca: Arc<dyn Odbiorca>,
    zdarzenia: mpsc::UnboundedSender<ZdarzenieSieci>,
    osoby: Mutex<Osoby>,
    /// Osobno, bo ustawienie ma przetrwać wstrzymanie i można je podać, zanim osoba trafi na listę.
    predkosci: Mutex<HashMap<Klucz, Predkosc>>,
    pub obcy: OnceLock<Arc<dyn Obcy>>,
    pub koniec: CancellationToken,
    pub zadania: TaskTracker,
    /// Znajomi przysłali nowe czasy: wybierz przekaźnik jeszcze raz.
    pub przekazniki_od_nowa: Notify,
    /// Sieć się zmieniła: zmierz wszystko jeszcze raz.
    pub zmierz: Notify,
    kolejny: AtomicU64,
    obcych: Semaphore,
    pub internet: AtomicBool,
    pub zmiany: Zmiany,
    pub router: Router,
    /// Numer rośnie przy każdej zmianie, także po ponownym uruchomieniu programu.
    przeszkoda: Mutex<(u64, Option<Przeszkoda>)>,
}

#[derive(Clone)]
pub struct NaszPrzekaznik {
    pub url: RelayUrl,
    /// Czasy do wszystkich, które ostatnio odpowiedziały.
    pub czasy: BTreeMap<RelayUrl, u32>,
}

#[derive(Default)]
struct Osoby {
    lista: HashMap<Klucz, Arc<Osoba>>,
    /// Już poza listą, ale ktoś od nich mógł jeszcze być w środku bramy.
    znikaja: Vec<Arc<Osoba>>,
}

pub struct Czesci {
    pub tozsamosc: Arc<Tozsamosc>,
    pub czasy: Czasy,
    pub petla: bool,
    pub punkty: Punkty,
    pub lista: Przekazniki,
    pub przekaznik: RelayUrl,
    pub odbiorca: Arc<dyn Odbiorca>,
    pub zdarzenia: mpsc::UnboundedSender<ZdarzenieSieci>,
}

impl Wezel {
    pub fn nowy(c: Czesci) -> Arc<Self> {
        let uruchomienie = u64::try_from(teraz_ms()).unwrap_or(0);
        Arc::new(Self {
            ja: c.tozsamosc.klucz(),
            tozsamosc: c.tozsamosc,
            uruchomienie,
            start: Instant::now(),
            srodowisko: tokio::runtime::Handle::current(),
            router: Router::nowy(c.petla),
            czasy: c.czasy,
            petla: c.petla,
            punkty: c.punkty,
            lista: c.lista,
            przekaznik: Mutex::new(NaszPrzekaznik { url: c.przekaznik, czasy: BTreeMap::new() }),
            odbiorca: c.odbiorca,
            zdarzenia: c.zdarzenia,
            osoby: Mutex::default(),
            predkosci: Mutex::default(),
            obcy: OnceLock::new(),
            koniec: CancellationToken::new(),
            zadania: TaskTracker::new(),
            przekazniki_od_nowa: Notify::new(),
            zmierz: Notify::new(),
            kolejny: AtomicU64::new(uruchomienie),
            obcych: Semaphore::new(OBCYCH),
            internet: AtomicBool::new(false),
            zmiany: Zmiany::default(),
            przeszkoda: Mutex::new((uruchomienie, None)),
        })
    }

    /// Czas od startu. Osoby liczą nim dzwonienie.
    pub fn teraz(&self) -> Duration {
        self.start.elapsed()
    }

    pub fn zglos(&self, z: ZdarzenieSieci) {
        let _ = self.zdarzenia.send(z);
    }

    fn osoby(&self) -> MutexGuard<'_, Osoby> {
        self.osoby.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn blokada_predkosci(&self) -> MutexGuard<'_, HashMap<Klucz, Predkosc>> {
        self.predkosci.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn predkosc(&self, klucz: &Klucz) -> Predkosc {
        self.blokada_predkosci().get(klucz).copied().unwrap_or_default()
    }

    fn osoba(&self, klucz: &Klucz) -> Option<Arc<Osoba>> {
        self.osoby().lista.get(klucz).cloned()
    }

    pub fn wszyscy(&self) -> Vec<Arc<Osoba>> {
        self.osoby().lista.values().cloned().collect()
    }

    fn blokada_przekaznika(&self) -> MutexGuard<'_, NaszPrzekaznik> {
        self.przekaznik.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn przekaznik(&self) -> NaszPrzekaznik {
        self.blokada_przekaznika().clone()
    }

    pub fn ustaw_przekaznik(&self, p: NaszPrzekaznik) {
        *self.blokada_przekaznika() = p;
    }

    pub fn powitanie(&self, polaczenie: Nr, proba: bool) -> Powitanie {
        let p = self.przekaznik();
        Powitanie::nasze(&self.tozsamosc, self.uruchomienie, polaczenie, proba, Some(p.url.to_string()), do_wyslania(&self.lista, &p.czasy))
    }

    pub fn powiedz_o_przekazniku(&self) {
        let p = self.przekaznik();
        let kolejny = self.kolejny.fetch_add(1, Relaxed) + 1;
        let co = Sterowanie::Przekaznik { kolejny, url: p.url.to_string(), czasy: do_wyslania(&self.lista, &p.czasy) };
        for o in self.wszyscy() {
            o.powiedz(&co);
        }
    }

    pub fn przeszkoda(&self) -> (u64, Option<Przeszkoda>) {
        *self.przeszkoda.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Znajomym powiedzą o tym ich opiekunowie. Gdy przeszkoda zniknęła, od razu szukamy drogi wprost.
    pub fn ustaw_przeszkode(&self, co: Option<Przeszkoda>) {
        {
            let mut p = self.przeszkoda.lock().unwrap_or_else(|e| e.into_inner());
            if p.1 == co {
                return;
            }
            *p = (p.0 + 1, co);
        }
        tracing::info!(?co, "zmieniło się to, co po naszej stronie zamyka drogę wprost");
        self.zglos(ZdarzenieSieci::Przeszkoda { kto: None, co });
        if co.is_none() {
            self.wszyscy().iter().for_each(|o| o.gesto());
        }
    }

    pub async fn przyjmuj(self: Arc<Self>, tor: Tor) {
        let punkt = match tor {
            Tor::Dom => self.punkty.dom.clone(),
            Tor::Zapas => self.punkty.drzwi.clone(),
        };
        let niepowitani = Arc::new(Semaphore::new(NIEPOWITANYCH));
        loop {
            let przyszlo = tokio::select! {
                _ = self.koniec.cancelled() => return,
                p = punkt.accept() => match p {
                    Some(p) => p,
                    None => return,
                },
            };
            let Ok(miejsce) = niepowitani.clone().try_acquire_owned() else {
                przyszlo.refuse();
                continue;
            };
            let w = self.clone();
            self.zadania.spawn(async move {
                let koniec = w.koniec.clone();
                tokio::select! {
                    _ = koniec.cancelled() => {}
                    _ = w.przyszlo(przyszlo, tor, miejsce) => {}
                }
            });
        }
    }

    async fn przyszlo(self: Arc<Self>, p: Incoming, tor: Tor, miejsce: tokio::sync::OwnedSemaphorePermit) {
        let pokretlo = Pokretlo::nowe(Predkosc::default());
        let (punkt, alpny): (_, &[&[u8]]) = match tor {
            Tor::Dom => (&self.punkty.dom, &[ALPN_DOM]),
            Tor::Zapas => (&self.punkty.drzwi, &[ALPN_DRZWI, ALPN_ZAPAS]),
        };
        let ustawienia = punkt
            .create_server_config_builder(alpny.iter().map(|a| a.to_vec()).collect())
            .set_transport_config(transport::ustawienia(pokretlo.clone()))
            .build();
        let Ok(przyjmowanie) = p.accept_with(Arc::new(ustawienia)) else { return };
        let Ok(Ok(p)) = timeout(self.czasy.powitanie, przyjmowanie).await else { return };
        if p.alpn() == ALPN_DRZWI {
            drop(miejsce);
            let (Ok(_miejsce), Some(obcy)) = (self.obcych.try_acquire(), self.obcy.get()) else {
                p.close(ramka::KOD_ODMOWA, b"");
                return;
            };
            obcy.obsluz(p).await;
            return;
        }
        let powitany = self.powitaj(&p, tor, pokretlo).await.is_some();
        if !powitany {
            // Zawsze tak samo, bez powodu: wstrzymana osoba ma widzieć to, co nieznana.
            p.close(ramka::KOD_ODMOWA, b"");
        }
    }

    async fn powitaj(&self, p: &Connection, tor: Tor, pokretlo: Arc<Pokretlo>) -> Option<()> {
        let (ich, odpowiedz) = powitanie::odbierajacy(p, self.czasy.powitanie).await.ok()?;
        let klucz = ich.sprawdz(tor, Klucz(*p.remote_id().as_bytes()), teraz_ms()).ok()?;
        let nasze = self.powitanie(ich.polaczenie, ich.proba);
        let osoba = self.osoba(&klucz)?;
        if !osoba.wpuszcza(&ich, tor) {
            return None;
        }
        // Najpierw odpowiedź, potem listy. Dzwoniący daje mało miejsca, dopóki jej nie dostanie, a czekające listy
        // zajęłyby je całe i obie strony czekałyby na siebie.
        powitanie::odpowiedz(odpowiedz, &nasze, self.czasy.powitanie).await.ok()?;
        osoba.przyjmij(p, ich, tor, pokretlo)?;
        Some(())
    }

    /// Wszystko, co da się zrobić od razu i bez czekania. Dzięki temu działa też przy porzuceniu.
    pub fn zgas(&self) {
        self.koniec.cancel();
        let mut osoby = self.osoby();
        for (_, o) in osoby.lista.drain() {
            o.zamknij(ramka::KOD_KONIEC);
        }
        // Bez tego węzeł i osoby trzymałyby się nawzajem i port UDP zostałby zajęty.
        osoby.znikaja.clear();
        self.zadania.close();
    }
}

/// Bez przekaźników, które podał inny znajomy. Łącząc się z nimi, ta osoba pokazałaby swój adres IP komuś, kogo nie zna.
fn do_wyslania(nasze: &Przekazniki, czasy: &BTreeMap<RelayUrl, u32>) -> Vec<(String, u32)> {
    let mut c: Vec<_> = czasy.iter().filter(|(u, _)| nasze.zna(u)).map(|(u, ms)| (u.to_string(), *ms)).collect();
    c.sort_by_key(|(_, ms)| *ms);
    c.truncate(32);
    c
}

/// Uchwyt dla programu. Porzucony gasi całą resztę, bo osoby i węzeł trzymają się nawzajem.
pub struct Polaczenia(pub Arc<Wezel>);

impl Drop for Polaczenia {
    fn drop(&mut self) {
        let _srodowisko = self.0.srodowisko.enter();
        self.0.zgas();
    }
}

#[async_trait]
impl Siec for Polaczenia {
    async fn osoby(&self, lista: Vec<Znajomy>) {
        let znikaja = {
            let mut osoby = self.0.osoby();
            if self.0.koniec.is_cancelled() {
                return;
            }
            let nowa: HashMap<Klucz, &Znajomy> =
                lista.iter().filter(|z| !z.wstrzymany && z.klucz != self.0.ja).map(|z| (z.klucz, z)).collect();
            let zbedne: Vec<Klucz> = osoby.lista.keys().filter(|k| !nowa.contains_key(k)).copied().collect();
            for k in zbedne {
                if let Some(o) = osoby.lista.remove(&k) {
                    // Ten sam kod, co przy odmowie: osoba nie dowiaduje się, że ją wstrzymano.
                    o.zamknij(ramka::KOD_ODMOWA);
                    osoby.znikaja.push(o);
                }
            }
            for (k, z) in nowa {
                match osoby.lista.get(&k) {
                    Some(o) => o.odswiez(z),
                    None => drop(osoby.lista.insert(k, Osoba::nowa(&self.0, z))),
                }
            }
            // Także te z poprzedniego wywołania, jeśli ktoś je porzucił w połowie czekania.
            osoby.znikaja.retain(|o| !o.brama.czy_pusto());
            osoby.znikaja.clone()
        };
        for o in znikaja {
            o.brama.pusto().await;
        }
    }

    async fn list(&self, do_kogo: Klucz, tresc: Bytes) -> Result<Bytes, BladSieci> {
        let o = self.0.osoba(&do_kogo).ok_or(BladSieci::PozaZasiegiem)?;
        if tresc.len() > MAX_RAMKA {
            tracing::error!(bajty = tresc.len(), "list dłuższy niż ramka, silnik powinien go podzielić");
            return Err(BladSieci::BrakPotwierdzenia);
        }
        listy::dorecz(&o, tresc).await
    }

    async fn plik(&self, do_kogo: Klucz) -> Result<Strumien, BladSieci> {
        let o = self.0.osoba(&do_kogo).ok_or(BladSieci::PozaZasiegiem)?;
        plik::otworz(&o).await
    }

    fn predkosc(&self, do_kogo: Klucz, p: Predkosc) {
        self.0.blokada_predkosci().insert(do_kogo, p);
        if let Some(o) = self.0.osoba(&do_kogo) {
            o.predkosc(p);
        }
    }

    fn zapukaj(&self, cel: Cel) -> Spotkanie {
        let _srodowisko = self.0.srodowisko.enter();
        match self.0.obcy.get() {
            Some(o) => o.zapukaj(cel),
            None => Spotkanie { zdarzenia: mpsc::channel(1).1, decyzje: mpsc::channel(1).0 },
        }
    }

    fn przyjmuj_nowych(&self, tak: bool) {
        let _srodowisko = self.0.srodowisko.enter();
        if let Some(o) = self.0.obcy.get() {
            o.przyjmuj_nowych(tak);
        }
    }

    fn obudz(&self) {
        let _srodowisko = self.0.srodowisko.enter();
        self.0.obudz();
    }

    async fn otworz_port(&self) -> bool {
        self.0.router.otworz(self.0.punkty.port, &self.0.punkty.dom).await
    }

    fn port(&self) -> u16 {
        self.0.punkty.port
    }

    fn opis(&self) -> Vec<String> {
        crate::opis::opis(&self.0)
    }

    async fn zamknij(&self) {
        let w = &self.0;
        w.zgas();
        let sprzatanie = async {
            w.punkty.zamknij().await;
            w.zadania.wait().await;
        };
        if timeout(ZAMYKANIE, sprzatanie).await.is_err() {
            tracing::debug!("zamykanie sieci trwało za długo, zostawiam resztę");
        }
    }
}
