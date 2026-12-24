//! Drzwi komputera: kto do kogo puka i co z tego widzi człowiek.
//!
//! „Nie teraz”, brak reakcji, wyłączone przyjmowanie i przekroczone limity wyglądają z zewnątrz tak samo: jak cisza.
//! Gdy oboje zapukają do siebie naraz, zostaje jedno połączenie, u obu stron to samo.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use iroh::{EndpointAddr, EndpointId, TransportAddr, endpoint::Connection};
use tokio::{
    runtime::Handle,
    sync::{Notify, Semaphore, mpsc, oneshot},
    task::JoinHandle,
    time::{Instant, sleep, sleep_until, timeout},
};
use wspolne::{
    Klucz, Nr,
    kod::Kod,
    okno::PowodKonca,
    protokol::{ALPN_DRZWI, PROTOKOL},
    styki::{Cel, DecyzjaSpotkania, Spotkanie, ZdarzenieSpotkania},
    teraz_ms,
    tozsamosc::{Punkt, PunktPodpisany, Tozsamosc},
};

use crate::{
    Katalog, KonfigDrzwi,
    liczydlo::Liczydlo,
    limity::Okno,
    rozmowa::{KROK, Ui, porownaj},
    uzgodnienie::Rola,
    wiadomosci::{Czytnik, Pisak, Tor, Wiadomosc},
    wizytowka::{self, Wizytowka},
};

/// Tylu obcych naraz trzymamy pod drzwiami. Następni odpadają od razu.
const OBCYCH: usize = 32;
/// Tyle kart może czekać, aż silnik je odbierze.
const PUKAN: usize = 16;
const SZUKANIE: Duration = Duration::from_secs(10);
const LACZENIE: Duration = Duration::from_secs(15);
const OGLOSZENIE_CO: Duration = Duration::from_secs(10 * 60);
const PONOWIENIE: Duration = Duration::from_secs(5);

pub struct Drzwi {
    k: KonfigDrzwi,
    liczydlo: Liczydlo,
    rt: Handle,
    do_silnika: mpsc::Sender<Spotkanie>,
    stan: Mutex<Stan>,
    obcy: Semaphore,
    oglos: Arc<Notify>,
    ogloszenie: JoinHandle<()>,
}

struct Stan {
    przyjmuje: bool,
    wychodzace: HashMap<Klucz, Wychodzace>,
    przychodzace: HashMap<Klucz, Przychodzace>,
    uciszone: HashMap<Klucz, Uciszone>,
    moje: Okno<Kod>,
    od_osoby: Okno<Klucz>,
    lacznie: Okno<()>,
}

/// Pukamy do tej osoby. Gdy ona też puka, jej połączenie może zastąpić nasze.
struct Wychodzace {
    nr: Nr,
    wyslane: bool,
    przejecie: oneshot::Sender<Tor>,
}

/// Ta osoba puka do nas i karta czeka na człowieka. Gdy sam zapuka do niej, przejmuje to połączenie.
struct Przychodzace {
    nr: Nr,
    kod: Kod,
    oddaj: oneshot::Sender<oneshot::Sender<Tor>>,
}

/// Pukanie bez karty albo już odłożone. Pukający o tym nie wie i czeka, więc gdy właściciel sam zapuka do tej osoby,
/// musi przejąć to połączenie: przy mniejszym kluczu tamta strona odrzuca nasze i trzyma się swojego.
struct Uciszone {
    nr: Nr,
    oddaj: oneshot::Sender<oneshot::Sender<Tor>>,
}

/// Co zrobić z pukaniem osoby, do której sami pukamy.
enum Naraz {
    Przejete,
    ZostajeNasze(Tor),
    Nie(Tor),
}

/// Czym skończyło się pukanie do nas.
enum Karta {
    Otwarta(Tor, Kod, Ui),
    /// Milczymy, ale strumień musi zostać otwarty. Porzucony mówi drugiej stronie „koniec”, a to już jest odpowiedź.
    Cisza(Tor),
    /// Połączenie prowadzi teraz ktoś inny: to zadanie, w którym sami pukamy do tej osoby.
    Oddana,
}

impl Drop for Drzwi {
    fn drop(&mut self) {
        self.ogloszenie.abort();
    }
}

impl Drzwi {
    /// Drugi wynik to pukania do nas, już z pierwszym zdarzeniem `Kto` w środku. Trzeba wołać w środowisku tokio.
    pub fn nowe(k: KonfigDrzwi) -> (Arc<Self>, mpsc::Receiver<Spotkanie>) {
        Self::z_liczydlem(k, Liczydlo::prawdziwe())
    }

    pub(crate) fn z_liczydlem(k: KonfigDrzwi, liczydlo: Liczydlo) -> (Arc<Self>, mpsc::Receiver<Spotkanie>) {
        let (do_silnika, pukania) = mpsc::channel(PUKAN);
        let oglos = Arc::new(Notify::new());
        let stan = Stan {
            przyjmuje: true,
            wychodzace: HashMap::new(),
            przychodzace: HashMap::new(),
            uciszone: HashMap::new(),
            moje: Okno::nowe(k.granice.od_osoby),
            od_osoby: Okno::nowe(k.granice.od_osoby),
            lacznie: Okno::nowe(k.granice.lacznie),
        };
        let ogloszenie = tokio::spawn(oglaszaj(k.tozsamosc.clone(), k.katalog.clone(), k.kod, oglos.clone()));
        let d = Self {
            k,
            liczydlo,
            rt: Handle::current(),
            do_silnika,
            stan: Mutex::new(stan),
            obcy: Semaphore::new(OBCYCH),
            oglos,
            ogloszenie,
        };
        (Arc::new(d), pukania)
    }

    fn stan(&self) -> MutexGuard<'_, Stan> {
        self.stan.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn przyjmuj_nowych(&self, tak: bool) {
        self.stan().przyjmuje = tak;
    }

    /// Inny przekaźnik znaczy zwykle nową sieć albo koniec uśpienia, więc wizytówkę wystawiamy od razu.
    /// Samego adresu na niej nie ma.
    pub fn moj_przekaznik(&self, _url: iroh::RelayUrl) {
        self.oglos.notify_one();
    }

    // ------------------------------------------------------------ pukamy my

    pub fn zapukaj(self: &Arc<Self>, cel: Cel) -> Spotkanie {
        let (mut ui, spotkanie) = Ui::nowe();
        let d = self.clone();
        self.rt.spawn(async move {
            let wynik = d.pukaj(cel, &mut ui).await;
            ui.koniec(wynik);
        });
        spotkanie
    }

    async fn pukaj(&self, cel: Cel, ui: &mut Ui) -> Result<wspolne::styki::NowyZnajomy, PowodKonca> {
        let (powiedz, mut mowione) = mpsc::channel(4);
        let droga = self.droga(cel, powiedz);
        tokio::pin!(droga);
        let (tor, rola, kod) = loop {
            tokio::select! {
                biased;
                Some(z) = mowione.recv() => ui.mow(z),
                w = &mut droga => {
                    while let Ok(z) = mowione.try_recv() {
                        ui.mow(z);
                    }
                    break w?;
                }
                _ = ui.porzucone() => return Err(PowodKonca::Zerwane),
            }
        };
        porownaj(tor, rola, kod, &self.k.tozsamosc, self.k.granice.porownanie, ui).await
    }

    /// Od kodu albo zaproszenia do otwartych drzwi. Porzucenie w dowolnej chwili zrywa połączenie i sprząta wpisy.
    async fn droga(&self, cel: Cel, ui: mpsc::Sender<ZdarzenieSpotkania>) -> Result<(Tor, Rola, Kod), PowodKonca> {
        let (klucz, kod, drzwi) = match cel {
            Cel::Kod(kod) if kod == self.k.kod => return Err(PowodKonca::Niema),
            Cel::Kod(kod) => match self.kto_puka_z_kodem(kod) {
                // Drzwi nie są potrzebne: przejmiemy połączenie, które już jest
                Some(klucz) => (klucz, kod, None),
                None => {
                    let w = self.znajdz(kod).await.ok_or(PowodKonca::Niema)?;
                    (w.klucz, kod, Some(w.drzwi))
                }
            },
            Cel::Zaproszenie(z) => (z.klucz, self.liczydlo.kod(&z.klucz).await.ok_or(PowodKonca::Niema)?, Some(z.drzwi)),
        };
        if klucz == self.k.tozsamosc.klucz() {
            return Err(PowodKonca::Niema);
        }
        let _ = ui.send(ZdarzenieSpotkania::Kto { klucz, kod }).await;

        let nr = Nr::losowy();
        let (przejecie, przejete) = oneshot::channel();
        let gotowy_tor = {
            let mut s = self.stan();
            let lezy = s.przychodzace.remove(&klucz).map(|p| p.oddaj).or_else(|| s.uciszone.remove(&klucz).map(|u| u.oddaj));
            let (tx, rx) = oneshot::channel();
            if lezy.is_some_and(|oddaj| oddaj.send(tx).is_ok()) {
                Some(rx)
            } else {
                if !s.moje.wolno(&kod, std::time::Instant::now()) {
                    return Err(PowodKonca::Limit);
                }
                s.wychodzace.insert(klucz, Wychodzace { nr, wyslane: false, przejecie });
                None
            }
        };
        if let Some(rx) = gotowy_tor {
            // Oboje sami poprosili o spotkanie, więc nikt nie pyta już o otwarcie
            let _ = ui.send(ZdarzenieSpotkania::Puka).await;
            return rx.await.map(|t| (t, Rola::Pukany, kod)).map_err(|_| PowodKonca::Zerwane);
        }
        let _wpis = Sprzatanie(|| {
            let mut s = self.stan();
            if s.wychodzace.get(&klucz).is_some_and(|w| w.nr == nr) {
                s.wychodzace.remove(&klucz);
            }
        });
        tokio::select! {
            t = przejete => t.map(|t| (t, Rola::Pukany, kod)).map_err(|_| PowodKonca::Zerwane),
            w = async {
                let drzwi = drzwi.ok_or(PowodKonca::Zerwane)?;
                self.zadzwon(klucz, kod, drzwi, nr, &ui).await.map(|t| (t, Rola::Pukajacy, kod))
            } => w,
        }
    }

    fn kto_puka_z_kodem(&self, kod: Kod) -> Option<Klucz> {
        self.stan().przychodzace.iter().find(|(_, p)| p.kod == kod).map(|(k, _)| *k)
    }

    async fn znajdz(&self, kod: Kod) -> Option<Wizytowka> {
        let odczytane = timeout(SZUKANIE, self.k.katalog.znajdz(kod.miejsce_spotkania())).await.ok()?;
        wizytowka::wybierz(&odczytane, kod, &self.liczydlo, teraz_ms()).await
    }

    async fn zadzwon(&self, klucz: Klucz, kod: Kod, drzwi: Klucz, nr: Nr, ui: &mpsc::Sender<ZdarzenieSpotkania>) -> Result<Tor, PowodKonca> {
        let id = EndpointId::from_bytes(drzwi.bajty()).map_err(|_| PowodKonca::Niema)?;
        let adres = EndpointAddr::from_parts(id, self.k.przekazniki.iter().cloned().map(TransportAddr::Relay));
        let p = match timeout(LACZENIE, self.k.punkt.connect(adres, ALPN_DRZWI)).await {
            Ok(Ok(p)) => p,
            _ => return Err(PowodKonca::Niema),
        };
        let (s, r) = p.open_bi().await.map_err(|_| PowodKonca::Zerwane)?;
        let (mut pisak, mut czytnik) = (Pisak(s), Czytnik::nowy(r));
        let moje = self.k.tozsamosc.podpisz_punkt(Punkt::Drzwi, teraz_ms());
        let nasze = {
            let mut s = self.stan();
            let wpis = s.wychodzace.get_mut(&klucz).filter(|w| w.nr == nr);
            let jest = wpis.is_some();
            if let Some(w) = wpis {
                w.wyslane = true;
                s.moje.zapisz(kod, std::time::Instant::now());
            }
            jest
        };
        if !nasze {
            // Ta osoba zapukała pierwsza i właśnie przejmujemy jej połączenie
            return std::future::pending().await;
        }
        let pukam = pisak.pisz(&Wiadomosc::Pukam { wersja: PROTOKOL, nr, drzwi: moje.clone() }).await?;
        let _ = ui.send(ZdarzenieSpotkania::Puka).await;
        // Odrobinę dłużej niż karta u drugiej osoby, żeby kliknięcie w ostatniej chwili jeszcze doszło
        let ile = self.k.granice.pukanie.mul_f64(13.0 / 12.0);
        match timeout(ile, czytnik.czytaj()).await {
            Err(_) => Err(PowodKonca::Cisza),
            Ok(Ok((Wiadomosc::Otwieram { drzwi: ich, zobowiazanie }, _))) if ich.klucz == klucz && dobry_punkt(&ich, &p) => {
                Ok(Tor { p, pisak, czytnik, nr, pukam, moje, ich, zobowiazanie: Some(zobowiazanie) })
            }
            Ok(_) => Err(PowodKonca::Zerwane),
        }
    }

    // ------------------------------------------------------------ pukają do nas

    /// Przyszło połączenie z ALPN „drzwi”. Wraca dopiero, gdy spotkanie się skończy.
    pub async fn obsluz(self: &Arc<Self>, p: Connection) {
        let Ok(_miejsce) = self.obcy.try_acquire() else { return p.close(0u32.into(), b"") };
        let start = Instant::now();
        let Ok(Some(tor)) = timeout(KROK, self.przeczytaj_pukanie(&p)).await else { return p.close(0u32.into(), b"") };
        let tor = match self.karta(tor, start).await {
            Karta::Otwarta(tor, kod, mut ui) => {
                let wynik = porownaj(tor, Rola::Pukany, kod, &self.k.tozsamosc, self.k.granice.porownanie, &mut ui).await;
                return ui.koniec(wynik);
            }
            Karta::Oddana => return,
            Karta::Cisza(tor) => tor,
        };
        // Cisza jest taka sama bez względu na powód. Uczciwy pukający sam odejdzie, a na innego nie czekamy bez końca.
        let (klucz, nr) = (tor.ich.klucz, Nr::losowy());
        let (oddaj, oddane) = oneshot::channel();
        self.stan().uciszone.insert(klucz, Uciszone { nr, oddaj });
        let _wpis = Sprzatanie(|| {
            let mut s = self.stan();
            if s.uciszone.get(&klucz).is_some_and(|u| u.nr == nr) {
                s.uciszone.remove(&klucz);
            }
        });
        tokio::select! {
            Ok(dokad) = oddane => {
                let _ = dokad.send(tor);
            }
            _ = p.closed() => {}
            _ = sleep_until(start + self.k.granice.pukanie * 2) => p.close(0u32.into(), b""),
        }
    }

    async fn przeczytaj_pukanie(&self, p: &Connection) -> Option<Tor> {
        let (s, r) = p.accept_bi().await.ok()?;
        let mut czytnik = Czytnik::nowy(r);
        let (w, pukam) = czytnik.czytaj().await.ok()?;
        let Wiadomosc::Pukam { wersja: PROTOKOL, nr, drzwi: ich } = w else { return None };
        if !dobry_punkt(&ich, p) {
            return None;
        }
        let moje = self.k.tozsamosc.podpisz_punkt(Punkt::Drzwi, teraz_ms());
        Some(Tor { p: p.clone(), pisak: Pisak(s), czytnik, nr, pukam, moje, ich, zobowiazanie: None })
    }

    async fn karta(&self, tor: Tor, start: Instant) -> Karta {
        let klucz = tor.ich.klucz;
        if klucz == self.k.tozsamosc.klucz() {
            return Karta::Cisza(tor);
        }
        let tor = {
            let mut s = self.stan();
            match self.naraz(&mut s, tor) {
                Naraz::Nie(t) => {
                    let teraz = std::time::Instant::now();
                    if !s.przyjmuje || !s.od_osoby.wolno(&klucz, teraz) || !s.lacznie.wolno(&(), teraz) {
                        return Karta::Cisza(t);
                    }
                    s.od_osoby.zapisz(klucz, teraz);
                    s.lacznie.zapisz((), teraz);
                    t
                }
                Naraz::Przejete => return Karta::Oddana,
                Naraz::ZostajeNasze(t) => return Karta::Cisza(t),
            }
        };
        let Some(kod) = self.liczydlo.kod(&klucz).await else { return Karta::Cisza(tor) };
        let nr = Nr::losowy();
        let (oddaj, oddane) = oneshot::channel();
        let tor = {
            let mut s = self.stan();
            // Kod liczył się sekundę i w tym czasie właściciel mógł sam do tej osoby zapukać
            let t = match self.naraz(&mut s, tor) {
                Naraz::Nie(t) => t,
                Naraz::Przejete => return Karta::Oddana,
                Naraz::ZostajeNasze(t) => return Karta::Cisza(t),
            };
            // Nowsze pukanie tej samej osoby zastępuje starsze: tamta karta zniknie, bo ginie jej drugi koniec
            s.przychodzace.insert(klucz, Przychodzace { nr, kod, oddaj });
            t
        };
        let _wpis = Sprzatanie(|| {
            let mut s = self.stan();
            if s.przychodzace.get(&klucz).is_some_and(|p| p.nr == nr) {
                s.przychodzace.remove(&klucz);
            }
        });
        let (mut ui, spotkanie) = Ui::nowe();
        ui.mow(ZdarzenieSpotkania::Kto { klucz, kod });
        if self.do_silnika.try_send(spotkanie).is_err() {
            return Karta::Cisza(tor);
        }
        let otwarte = async {
            loop {
                match ui.decyzje.recv().await {
                    Some(DecyzjaSpotkania::Otworz) => return true,
                    Some(DecyzjaSpotkania::NieTeraz) | None => return false,
                    Some(_) => {}
                }
            }
        };
        let otwarte = tokio::select! {
            o = oddane => {
                if let Ok(dokad) = o {
                    let _ = dokad.send(tor);
                }
                ui.koniec(Err(PowodKonca::Cisza));
                return Karta::Oddana;
            }
            o = otwarte => o,
            _ = tor.p.closed() => false,
            _ = sleep_until(start + self.k.granice.pukanie) => false,
        };
        if otwarte {
            return Karta::Otwarta(tor, kod, ui);
        }
        ui.koniec(Err(PowodKonca::Cisza));
        Karta::Cisza(tor)
    }

    /// Obie strony rozstrzygają tak samo, bo obie wiedzą, czy same zdążyły zapukać, i obie znają oba klucze:
    /// kto jeszcze nie zapukał, bierze cudze połączenie, a gdy zapukali oboje, zostaje to od mniejszego klucza.
    fn naraz(&self, s: &mut Stan, tor: Tor) -> Naraz {
        let klucz = tor.ich.klucz;
        match s.wychodzace.get(&klucz) {
            None => Naraz::Nie(tor),
            Some(w) if w.wyslane && self.k.tozsamosc.klucz().bajty() < klucz.bajty() => Naraz::ZostajeNasze(tor),
            Some(_) => {
                if let Some(w) = s.wychodzace.remove(&klucz) {
                    let _ = w.przejecie.send(tor);
                }
                Naraz::Przejete
            }
        }
    }
}

/// Punkt podpisany kluczem Przesmyku musi być tym, z którym naprawdę rozmawiamy.
fn dobry_punkt(d: &PunktPodpisany, p: &Connection) -> bool {
    d.ktory == Punkt::Drzwi && d.punkt.bajty() == p.remote_id().as_bytes() && d.sprawdz(teraz_ms()).is_ok()
}

struct Sprzatanie<F: Fn()>(F);

impl<F: Fn()> Drop for Sprzatanie<F> {
    fn drop(&mut self) {
        (self.0)();
    }
}

/// Wizytówka leży pod kodem także przy wyłączonym przyjmowaniu nowych, bo jej brak by je zdradził.
async fn oglaszaj(t: Arc<Tozsamosc>, katalog: Arc<dyn Katalog>, kod: Kod, budzik: Arc<Notify>) {
    let mut przerwa = PONOWIENIE;
    loop {
        let wizytowka = wizytowka::wypisz(&t, teraz_ms());
        let ile = match timeout(SZUKANIE * 2, katalog.opublikuj(kod.miejsce_spotkania(), wizytowka)).await {
            Ok(Ok(())) => {
                przerwa = PONOWIENIE;
                OGLOSZENIE_CO
            }
            _ => {
                tracing::info!("wizytówka nie wystawiona, spróbuję za {} s", przerwa.as_secs());
                let teraz = przerwa;
                przerwa = (przerwa * 2).min(OGLOSZENIE_CO);
                teraz
            }
        };
        tokio::select! {
            _ = sleep(ile) => {}
            _ = budzik.notified() => sleep(Duration::from_millis(500)).await,
        }
    }
}
