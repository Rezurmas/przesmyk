//! Wątek silnika: kolejka zdarzeń, terminy i wykonywanie skutków.

use std::{
    cmp::Reverse,
    collections::BinaryHeap,
    path::PathBuf,
    sync::Arc,
    time::Duration,
};

use anyhow::{Context as _, Result};
use baza::Baza;
use bytes::Bytes;
use tokio::{
    runtime::Handle,
    sync::{mpsc, oneshot, watch},
    time::{Instant, timeout_at},
};
use wspolne::{
    Klucz, Nr,
    okno::{Kierunek, Klopot, Polecenie, Ruch, StanOkna, Wtyczka, Wynik, ZKarty},
    protokol::{List, Odbior},
    rura::{Odpowiedz, Rozmowa},
    styki::{
        BladKlod, BladPlikow, BladSieci, Kanal, Siec, Spisane, StanLacza, Strumien, ZdarzeniePlikow, ZdarzenieSieci, ZdarzenieSpotkania, Znajomy,
    },
};

use crate::{
    Czesci, DoSystemu, KonfigSilnika, Silnik, Wyjscia,
    granice::{Granica, granica},
    kontekst::Kontekst,
    narzedzia::Uzycie,
    pamiec::{Czekajace, Pamiec, Przebieg, nowe_id},
    skutek::{Budzik, Skutek},
};

pub enum Zdarzenie {
    ListZSieci { od: Klucz, tresc: Bytes, odp: oneshot::Sender<Option<Bytes>> },
    PlikZSieci { od: Klucz, s: Strumien },
    Siec(ZdarzenieSieci),
    Wyslany { osoba: i64, nr: Nr, wynik: Result<Odbior, BladSieci> },
    Pliki(ZdarzeniePlikow),
    Spisane { nr: Nr, wynik: Result<Spisane, BladPlikow> },
    Przyjeta { nr: Nr, wynik: Result<(), BladPlikow> },
    WyslanaPaczka { nr: Nr, wynik: Result<(), BladPlikow> },
    Claude { przebieg: u64, wynik: Result<String, BladKlod> },
    Zadzwonione { sesja: String, wynik: Result<(), BladKlod> },
    Wtyczka { stan: Wtyczka, blad: Option<String> },
    Spotkanie { id: u64, z: ZdarzenieSpotkania },
    Polecenie { p: Polecenie, odp: oneshot::Sender<Wynik> },
    ZKarty(ZKarty),
    WybranoFolder { osoba: Option<i64>, folder: PathBuf, odp: oneshot::Sender<Wynik> },
    WybranoPliki { osoba: i64, sciezki: Vec<PathBuf>, odp: oneshot::Sender<Wynik> },
    Rozmowa { r: Rozmowa, odp: oneshot::Sender<Odpowiedz> },
    /// Skończył się program Claude Code o tym znaku.
    ProcesZniknal(String),
    Narzedzie { id: u64, u: Uzycie, odp: oneshot::Sender<Odpowiedz> },
    /// Claude Code potwierdził, że dostał wynik.
    Odebrane { id: u64 },
    /// Claude Code zniknął, zanim to potwierdził.
    Porzucone { id: u64 },
    /// Drugi egzemplarz programu prosi, żeby pokazać okno tego.
    PokazOkno,
    Obudzony,
    Zakoncz(oneshot::Sender<()>),
}

pub struct Watek {
    pub(crate) konfig: KonfigSilnika,
    pub(crate) baza: Baza,
    pub(crate) czesci: Czesci,
    pub(crate) uchwyt: Silnik,
    pub(crate) pam: Pamiec,
    tokio: Handle,
    budziki: BinaryHeap<Reverse<(Instant, u64)>>,
    ktore: std::collections::HashMap<u64, Budzik>,
    odpowiedzi: std::collections::HashMap<u64, oneshot::Sender<Odpowiedz>>,
    stan: watch::Sender<Arc<StanOkna>>,
    numer_stanu: u64,
    /// Lista dla sieci. Jedno zadanie podaje ją po kolei, więc starsza nigdy nie wyprzedzi nowszej.
    osoby: watch::Sender<Vec<Znajomy>>,
    ruch: mpsc::UnboundedSender<Ruch>,
    system: mpsc::UnboundedSender<DoSystemu>,
    /// Do tej pory nic nie wygasa, bo program dopiero ruszył albo komputer się obudził.
    laska_do: Instant,
    ostatni_obrot: i64,
}

pub fn uruchom(
    konfig: KonfigSilnika,
    baza: Baza,
    czesci: Czesci,
    uchwyt: Silnik,
    kolejka: mpsc::UnboundedReceiver<Zdarzenie>,
) -> Result<Wyjscia> {
    let (ruch, ruch_rx) = mpsc::unbounded_channel();
    let (system, system_rx) = mpsc::unbounded_channel();
    let teraz = (konfig.zegar)();
    let laska_do = Instant::now() + konfig.czasy.laska;
    let pam = Pamiec::default();
    let pierwszy = crate::okno::stan(&baza.widok(), &pam, &konfig, 0)?;
    let (stan, stan_rx) = watch::channel(Arc::new(pierwszy));
    let mut w = Watek {
        konfig,
        baza,
        czesci,
        uchwyt,
        pam,
        tokio: Handle::current(),
        budziki: BinaryHeap::new(),
        ktore: Default::default(),
        odpowiedzi: Default::default(),
        stan,
        numer_stanu: 0,
        osoby: watch::channel(vec![]).0,
        ruch,
        system,
        laska_do,
        ostatni_obrot: teraz,
    };
    std::thread::Builder::new()
        .name("silnik".into())
        .spawn(move || {
            let h = w.tokio.clone();
            h.block_on(async move {
                w.start().await;
                w.petla(kolejka).await;
            });
        })
        .context("nie mogę uruchomić wątku silnika")?;
    Ok(Wyjscia { stan: stan_rx, ruch: ruch_rx, system: system_rx })
}

/// Sen komputera poznajemy po tym, że zegar poszedł do przodu o wiele dalej, niż mieliśmy czekać.
const SKOK_ZEGARA_MS: i64 = 90_000;
/// Najdalej tak często budzi się pętla, gdy ma na co czekać.
const NAJDLUZSZY_OBROT: Duration = Duration::from_secs(30);

impl Watek {
    async fn petla(&mut self, mut kolejka: mpsc::UnboundedReceiver<Zdarzenie>) {
        loop {
            let z = match self.budziki.peek() {
                None => match kolejka.recv().await {
                    None => return,
                    z => z,
                },
                Some(Reverse((kiedy, _))) => {
                    let kiedy = (*kiedy).min(Instant::now() + NAJDLUZSZY_OBROT);
                    match timeout_at(kiedy, kolejka.recv()).await {
                        Ok(None) => return,
                        Ok(z) => z,
                        Err(_) => None,
                    }
                }
            };
            self.sprawdz_sen();
            match z {
                Some(Zdarzenie::Zakoncz(odp)) => {
                    self.zamknij().await;
                    let _ = odp.send(());
                    return;
                }
                Some(z) => self.obsluz(z),
                None => {}
            }
            self.budzik();
            // Gdy jest następne zdarzenie, okno poczeka na nowszy stan
            if kolejka.is_empty() {
                self.odswiez_karte();
                self.pokaz_stan();
            }
        }
    }

    fn sprawdz_sen(&mut self) {
        let teraz = (self.konfig.zegar)();
        let skok = teraz - std::mem::replace(&mut self.ostatni_obrot, teraz);
        // Bez budzików pętla śpi dowolnie długo, wtedy długa cisza nic nie znaczy, ale łaska niczego nie psuje
        if skok > SKOK_ZEGARA_MS {
            self.laska_do = Instant::now() + self.konfig.czasy.laska;
            self.nastaw_wygasanie(); // stary budzik liczył czas, którego we śnie nie było
        }
    }

    async fn start(&mut self) {
        // Sprawdzenie wtyczki potrafi potrwać, a listy nie mają na co czekać
        let (klod, u) = (self.czesci.klod.clone(), self.uchwyt.clone());
        self.pam.wtyczka = Some(Wtyczka::Trwa);
        self.tokio.spawn(async move { u.zdarzenie(Zdarzenie::Wtyczka { stan: klod.wtyczka().await, blad: None }) });
        // Zgody na paczki muszą być gotowe, zanim sieć wpuści pierwszy strumień
        match self.po_starcie() {
            Ok(paczki) => self.wznow_paczki(paczki).await,
            Err(e) => self.blad_bazy(&e),
        }
        let (nowi, znajomi) = (self.baza.widok().ustawienie("nowi").ok().flatten().unwrap_or(true), self.znajomi());
        self.czesci.siec.przyjmuj_nowych(nowi);
        self.czesci.siec.osoby(znajomi).await;
        let (siec, mut lista) = (self.czesci.siec.clone(), self.osoby.subscribe());
        self.tokio.spawn(async move {
            while lista.changed().await.is_ok() {
                let l = lista.borrow_and_update().clone();
                siec.osoby(l).await;
            }
        });
        self.transakcja(|k| {
            for o in k.w.osoby()? {
                k.predkosc(&o);
            }
            k.zrob(Skutek::Automat);
            Ok(())
        });
        self.nastaw_wygasanie();
        self.pokaz_stan();
    }

    async fn zamknij(&mut self) {
        if let Some(p) = self.pam.przebieg.take() {
            p.przerwij.abort();
        }
        for p in self.pam.paczki.values_mut() {
            if let Some(z) = p.zadanie.take() {
                z.abort();
            }
        }
        self.czesci.siec.zamknij().await;
    }

    /// Jedno zdarzenie, jedna transakcja. Skutki ruszają dopiero po trwałym zapisie, a po nieudanym przepadają.
    pub(crate) fn transakcja<T>(&mut self, f: impl FnOnce(&mut Kontekst) -> Result<T>) -> Option<T> {
        let Self { baza, pam, konfig, czesci, .. } = self;
        let teraz = (konfig.zegar)();
        let w = baza.zapisz(|w| {
            let mut k = Kontekst { w, pam, k: konfig, klod: &*czesci.klod, teraz, skutki: vec![] };
            let t = f(&mut k)?;
            granica(Granica::PrzedZapisem);
            Ok((t, k.skutki))
        });
        match w {
            Ok((t, skutki)) => {
                granica(Granica::PoZapisie);
                self.pam.klopoty.remove("dysk");
                for s in skutki {
                    self.wykonaj(s);
                }
                Some(t)
            }
            Err(e) => {
                self.blad_bazy(&e);
                None
            }
        }
    }

    fn blad_bazy(&mut self, e: &anyhow::Error) {
        tracing::error!(blad = format!("{e:#}"), "zdarzenie nieobsłużone");
        // Zwykły błąd logiki nie jest kłopotem z dyskiem, więc okno mówi tylko o tym drugim
        if e.chain().any(|c| c.to_string().contains("zapis na dysk") || c.to_string().contains("disk")) {
            let tekst = "Nie mogę zapisywać na dysku. Listy poczekają u nadawców, dopóki nie zwolnisz miejsca.".to_owned();
            self.pam.klopoty.insert("dysk".into(), Klopot::programu("dysk", tekst));
        }
    }

    fn obsluz(&mut self, z: Zdarzenie) {
        match z {
            Zdarzenie::ListZSieci { od, tresc, odp } => {
                // Gdy transakcja się nie uda, `odp` przepada razem z nią i nadawca nie dostaje potwierdzenia
                self.transakcja(|k| k.list_z_sieci(od, &tresc, odp));
            }
            Zdarzenie::PlikZSieci { od, s } => {
                let wolno = self.transakcja(|k| Ok(k.w.osoba_klucza(&od)?.is_some_and(|o| !o.stop) && !k.pauza()?));
                if wolno == Some(true) {
                    let p = self.czesci.pliki.clone();
                    self.tokio.spawn(async move { p.strumien(od, s).await });
                }
            }
            Zdarzenie::Siec(z) => self.z_sieci(z),
            Zdarzenie::Wyslany { osoba, nr, wynik } => self.wyslany(osoba, nr, wynik),
            Zdarzenie::Pliki(z) => self.z_plikow(z),
            Zdarzenie::Spisane { nr, wynik } => {
                self.transakcja(|k| k.spisane(nr, wynik));
            }
            Zdarzenie::Przyjeta { nr, wynik } => {
                self.transakcja(|k| k.przyjeta(nr, wynik));
            }
            Zdarzenie::WyslanaPaczka { nr, wynik } => self.wyslana_paczka(nr, wynik),
            Zdarzenie::Claude { przebieg, wynik } => self.claude_skonczyl(przebieg, wynik),
            Zdarzenie::Zadzwonione { sesja, wynik } => {
                if wynik == Err(BladKlod::RozmowaZamknieta) {
                    self.zamknieta_rozmowa(&sesja);
                }
            }
            Zdarzenie::Wtyczka { stan, blad } => {
                self.pam.wtyczka = Some(stan);
                match blad {
                    Some(tekst) => {
                        self.pam.klopoty.insert("wtyczka".into(), Klopot::programu("wtyczka", tekst));
                    }
                    None => {
                        self.pam.klopoty.remove("wtyczka");
                    }
                }
            }
            Zdarzenie::Spotkanie { id, z } => self.spotkanie(id, z),
            Zdarzenie::Polecenie { p, odp } => self.polecenie(p, odp),
            Zdarzenie::ZKarty(p) => self.z_karty(p),
            Zdarzenie::WybranoFolder { osoba, folder, odp } => self.wybrano_folder(osoba, folder, odp),
            Zdarzenie::WybranoPliki { osoba, sciezki, odp } => {
                self.transakcja(|k| {
                    let w = k.wybrano_pliki(osoba, sciezki)?;
                    k.zrob(Skutek::Wynik(odp, w));
                    Ok(())
                });
            }
            Zdarzenie::Rozmowa { r, odp } => self.rozmowa(r, odp),
            Zdarzenie::ProcesZniknal(p) => self.zamkniete_rozmowy(&p, None),
            Zdarzenie::Narzedzie { id, u, odp } => {
                self.odpowiedzi.insert(id, odp);
                if self.transakcja(|k| k.narzedzie(id, u)).is_none() {
                    self.oddaj(id, "Przesmyk nie mógł tego zapisać. Nic nie zostało wysłane, spróbuj jeszcze raz.".into(), true, vec![]);
                }
            }
            Zdarzenie::Odebrane { id } => {
                if let Some(p) = self.pam.niepotwierdzone.remove(&id).filter(|p| !p.is_empty()) {
                    self.transakcja(|k| k.przeczytane(&p));
                }
            }
            Zdarzenie::Porzucone { id } => {
                self.odpowiedzi.remove(&id);
                let czekala = self.pam.narzedzia.remove(&id).map(|c| c.sesja);
                // Nikt nie zobaczył wyniku, więc listy zostają nieprzeczytane i zadzwonią
                if let Some(p) = self.pam.niepotwierdzone.remove(&id) {
                    self.transakcja(|k| k.oddaj_ponownie(&p));
                } else if let Some(s) = czekala {
                    self.wykonaj(Skutek::Dzwonek(s));
                }
            }
            Zdarzenie::PokazOkno => self.wykonaj(Skutek::System(DoSystemu::PokazOkno { sprawa: None, odpisz: false })),
            Zdarzenie::Obudzony => {
                self.laska_do = Instant::now() + self.konfig.czasy.laska;
                self.nastaw_wygasanie();
                self.czesci.siec.obudz();
                for w in self.pam.wysylanie.values_mut() {
                    w.nie_wczesniej = None;
                }
                self.transakcja(|k| {
                    for o in k.w.osoby()? {
                        k.zrob(Skutek::Rusz(o.id));
                    }
                    Ok(())
                });
            }
            Zdarzenie::Zakoncz(_) => unreachable!("obsłużone w pętli"),
        }
    }

    // ------------------------------------------------------------ terminy

    pub(crate) fn nastaw(&mut self, za: Duration, b: Budzik) {
        let id = nowe_id();
        self.budziki.push(Reverse((Instant::now() + za, id)));
        self.ktore.insert(id, b);
    }

    fn budzik(&mut self) {
        while let Some(Reverse((kiedy, id))) = self.budziki.peek().copied()
            && kiedy <= Instant::now()
        {
            self.budziki.pop();
            match self.ktore.remove(&id) {
                None => {}
                Some(Budzik::Narzedzie(id)) => {
                    if let Some(c) = self.pam.narzedzia.remove(&id) {
                        self.transakcja(|k| k.narzedzie_minelo(id, &c.pytanie, &c.sesja));
                    }
                }
                Some(Budzik::Ponow(osoba)) => self.rusz(osoba),
                Some(Budzik::Wygasanie) => self.wygaszanie(),
                Some(Budzik::Karta(numer)) => self.schowaj_karte(numer),
                Some(Budzik::Dzwonek(sesja) | Budzik::DzwonekPozniej(sesja)) => self.zadzwon(sesja),
                Some(Budzik::Paczka(nr)) => self.pchnij_paczke(nr),
                Some(Budzik::Pukanie(id)) => self.pukanie_minelo(id),
            }
        }
    }

    fn wygaszanie(&mut self) {
        let laska = self.laska_do.saturating_duration_since(Instant::now());
        if laska > Duration::ZERO {
            return self.nastaw(laska, Budzik::Wygasanie);
        }
        self.transakcja(|k| k.wygas());
        self.nastaw_wygasanie();
    }

    /// Jeden budzik na najbliższy termin. Zegar komputera można przestawić, dlatego co najmniej raz na godzinę patrzymy znowu.
    pub(crate) fn nastaw_wygasanie(&mut self) {
        self.ktore.retain(|_, b| *b != Budzik::Wygasanie);
        if let Ok(Some(kiedy)) = self.baza.widok().najblizsze_wygasniecie() {
            let za = (kiedy - (self.konfig.zegar)()).clamp(0, 3_600_000) as u64;
            self.nastaw(Duration::from_millis(za), Budzik::Wygasanie);
        }
    }

    // ------------------------------------------------------------ skutki

    pub(crate) fn wykonaj(&mut self, s: Skutek) {
        match s {
            Skutek::Potwierdz(odp, o) => {
                let _ = odp.send(serde_json::to_vec(&o).ok().map(Bytes::from));
                granica(Granica::PoPotwierdzeniu);
            }
            Skutek::Rusz(osoba) => {
                self.rusz(osoba);
                if !self.ktore.values().any(|b| *b == Budzik::Wygasanie) {
                    self.nastaw_wygasanie();
                }
            }
            Skutek::Osoby => {
                let _ = self.osoby.send(self.znajomi());
            }
            Skutek::Predkosc(k, p) => self.czesci.siec.predkosc(k, p),
            Skutek::Dzwonek(sesja) => {
                let b = Budzik::Dzwonek(sesja);
                if !self.ktore.values().any(|x| *x == b) {
                    self.nastaw(self.konfig.czasy.dzwonek, b);
                }
            }
            Skutek::Odczytane(sesja) => {
                if let Some(z) = self.pam.rozmowy.get_mut(&sesja) {
                    z.dzwonione = None;
                }
            }
            Skutek::OdpowiedzZaczepu(odp, dopisz) => {
                let _ = odp.send(Odpowiedz::Dobrze { dopisz });
            }
            Skutek::Narzedzie { id, tekst, blad, oddaje } => self.oddaj(id, tekst, blad, oddaje),
            Skutek::CzekajNarzedziem { id, pytanie, sesja } => {
                self.pam.narzedzia.insert(id, Czekajace { pytanie, sesja });
                self.nastaw(self.konfig.czasy.narzedzie, Budzik::Narzedzie(id));
            }
            Skutek::Claude { pytanie, nr, osoba, zadanie } => {
                let id = nowe_id();
                let (klod, u) = (self.czesci.klod.clone(), self.uchwyt.clone());
                let z = self.tokio.spawn(async move {
                    let wynik = klod.odpowiedz(zadanie).await;
                    u.zdarzenie(Zdarzenie::Claude { przebieg: id, wynik });
                });
                self.pam.przebieg = Some(Przebieg { id, pytanie, nr, osoba, przerwij: z.abort_handle() });
            }
            Skutek::ZatrzymajClaude => {
                if let Some(p) = self.pam.przebieg.take() {
                    p.przerwij.abort();
                }
            }
            Skutek::Automat => {
                if self.pam.przebieg.is_none() {
                    self.transakcja(|k| k.nastepne_zadanie());
                }
            }
            Skutek::Spisz { nr, zrodla } => {
                let (p, u) = (self.czesci.pliki.clone(), self.uchwyt.clone());
                self.tokio.spawn(async move {
                    let wynik = p.spisz(nr, zrodla).await;
                    u.zdarzenie(Zdarzenie::Spisane { nr, wynik });
                });
            }
            Skutek::Przyjmij { od, co, cel } => {
                let (p, u, nr) = (self.czesci.pliki.clone(), self.uchwyt.clone(), co.nr);
                self.tokio.spawn(async move {
                    let wynik = p.przyjmij(od, co, cel).await;
                    u.zdarzenie(Zdarzenie::Przyjeta { nr, wynik });
                });
            }
            Skutek::WyslijPaczke { nr, komu } => self.wyslij_paczke(nr, komu),
            Skutek::PorzucPaczke(nr) => {
                if let Some(z) = self.pam.paczki.remove(&nr).and_then(|p| p.zadanie) {
                    z.abort();
                }
                self.pam.decyzje.remove(&nr);
                let p = self.czesci.pliki.clone();
                self.tokio.spawn(async move { p.porzuc(nr).await });
            }
            Skutek::UsunLustro(osoba) => {
                let k = self.czesci.klod.clone();
                self.tokio.spawn(async move { k.usun_lustro(osoba).await });
            }
            Skutek::Ruch(r) => self.pokaz_ruch(r),
            Skutek::Przelot { osoba, kierunek, karta, przeciecie, sprawa } => self.przelot(osoba, kierunek, karta, przeciecie, sprawa),
            Skutek::Sprawa(id) => self.pokaz_sprawe(id),
            Skutek::Decyzja(nr, kolejny, d) => {
                self.pam.decyzje.insert(nr, (kolejny, d));
            }
            Skutek::System(d) => {
                let _ = self.system.send(d);
            }
            Skutek::Klopot(k) => {
                self.pam.klopoty.insert(k.id.clone(), k);
            }
            Skutek::Budzik(za, b) => self.nastaw(za, b),
            Skutek::Wynik(odp, w) => {
                let _ = odp.send(w);
            }
        }
    }

    fn oddaj(&mut self, id: u64, tekst: String, blad: bool, oddaje: Vec<i64>) {
        self.pam.narzedzia.remove(&id);
        let odebral = self.odpowiedzi.remove(&id).is_some_and(|odp| odp.send(Odpowiedz::Wynik { tekst, blad }).is_ok());
        if oddaje.is_empty() {
            return;
        }
        if odebral {
            self.pam.niepotwierdzone.insert(id, oddaje);
        } else {
            // Claude Code zniknął w tej samej chwili, więc listy zadzwonią
            self.transakcja(|k| k.oddaj_ponownie(&oddaje));
        }
    }

    pub(crate) fn wyslij_ruch(&self, r: Ruch) {
        let _ = self.ruch.send(r);
    }

    pub(crate) fn zadanie(&self, f: impl Future<Output = ()> + Send + 'static) -> tokio::task::AbortHandle {
        self.tokio.spawn(f).abort_handle()
    }

    pub(crate) fn kanal(&self, komu: Klucz) -> Arc<dyn Kanal> {
        struct Do(Arc<dyn Siec>, Klucz);
        #[async_trait::async_trait]
        impl Kanal for Do {
            async fn otworz(&self) -> Result<Strumien, BladSieci> {
                self.0.plik(self.1).await
            }
        }
        Arc::new(Do(self.czesci.siec.clone(), komu))
    }

    fn znajomi(&self) -> Vec<Znajomy> {
        let w = self.baza.widok();
        let pauza = w.ustawienie("pauza").ok().flatten().unwrap_or(false);
        w.osoby().unwrap_or_default().iter().map(|o| o.znajomy(pauza)).collect()
    }

    // ------------------------------------------------------------ wysyłanie listów

    pub(crate) fn rusz(&mut self, osoba: i64) {
        const NARAZ: usize = 8;
        let w = self.baza.widok();
        let Ok(Some(o)) = w.osoba(osoba) else {
            self.pam.wysylanie.remove(&osoba);
            return;
        };
        if o.stop || w.ustawienie("pauza").ok().flatten().unwrap_or(false) {
            return;
        }
        let listy = w.wychodzace(osoba).unwrap_or_default();
        let stan = self.pam.wysylanie.entry(osoba).or_default();
        if !matches!(self.pam.lacza.get(&o.klucz), Some(StanLacza::Polaczono { .. })) {
            let swiezy = |l: &baza::Wychodzacy| crate::ruch::z_koperta(&l.tresc) && (self.konfig.zegar)() - l.utworzony < 5_000;
            if !stan.utknal && listy.iter().any(swiezy) {
                stan.utknal = true;
                self.wyslij_ruch(Ruch::Utknal { strona: o.strona, kod: o.kod, pieczec: self.konfig.kod.to_string() });
            }
            return;
        }
        stan.utknal = false;
        let mut przeloty = vec![];
        if stan.nie_wczesniej.is_some_and(|t| t > Instant::now()) {
            return; // budzik już na to czeka
        }
        for l in listy {
            if stan.w_drodze.len() >= NARAZ {
                break;
            }
            if !stan.w_drodze.insert(l.nr) {
                continue;
            }
            let przeciecie = crate::ruch::z_koperta(&l.tresc).then(|| (self.konfig.zegar)() + crate::ruch::PRZECIECIE_MS);
            if przeciecie.is_some() && stan.pokazane.insert(l.nr) {
                przeloty.extend(crate::ruch::karta_do(&o, &l.tresc));
            }
            let list = List { nr: l.nr, kolejny: l.kolejny, utworzony: l.utworzony, tresc: l.tresc, przeciecie };
            let (siec, u, klucz) = (self.czesci.siec.clone(), self.uchwyt.clone(), o.klucz);
            self.tokio.spawn(async move {
                let wynik = siec.list(klucz, list.zakoduj().into()).await;
                let wynik = wynik.and_then(|b| serde_json::from_slice(&b).map_err(|_| BladSieci::BrakPotwierdzenia));
                u.zdarzenie(Zdarzenie::Wyslany { osoba, nr: list.nr, wynik });
            });
        }
        if !przeloty.is_empty() {
            // Karta, na której człowiek odpowiedział, sama składa się w kopertę, więc musi zejść przed odlotem
            self.odswiez_karte();
        }
        for karta in przeloty {
            self.przelot(osoba, Kierunek::Do, karta, None, None);
        }
    }

    fn wyslany(&mut self, osoba: i64, nr: Nr, wynik: Result<Odbior, BladSieci>) {
        let stan = self.pam.wysylanie.entry(osoba).or_default();
        stan.w_drodze.remove(&nr);
        if matches!(wynik, Ok(Odbior::Zapisany | Odbior::ZlyList)) {
            stan.pokazane.remove(&nr);
        }
        let odstep = match wynik {
            Ok(o @ (Odbior::Zapisany | Odbior::ZlyList)) => {
                (stan.nieudane, stan.pelna_skrzynka, stan.nie_wczesniej) = (0, false, None);
                // Nieudany zapis u nas: list zostaje w kolejce i pójdzie jeszcze raz, a druga strona rozpozna powtórkę
                match self.transakcja(|k| k.dostarczony(osoba, nr, o == Odbior::Zapisany)) {
                    Some(()) => None,
                    None => Some(self.konfig.czasy.skrzynka_pelna),
                }
            }
            Ok(Odbior::SkrzynkaPelna) => {
                stan.pelna_skrzynka = true;
                Some(self.konfig.czasy.skrzynka_pelna)
            }
            // Poza zasięgiem: ruszy samo, gdy sieć powie, że osoba wróciła. Budzik jest na wypadek, gdyby już wróciła.
            Ok(Odbior::Inny) | Err(_) => {
                let p = &self.konfig.czasy.ponawianie;
                let ile = p.get(stan.nieudane).or(p.last()).copied().unwrap_or(Duration::from_secs(30));
                stan.nieudane += 1;
                Some(ile)
            }
        };
        match odstep {
            None => self.rusz(osoba),
            Some(ile) => {
                self.pam.wysylanie.entry(osoba).or_default().nie_wczesniej = Some(Instant::now() + ile);
                self.nastaw(ile, Budzik::Ponow(osoba));
            }
        }
    }

    // ------------------------------------------------------------ okno

    fn pokaz_stan(&mut self) {
        match crate::okno::stan(&self.baza.widok(), &self.pam, &self.konfig, self.numer_stanu + 1) {
            Err(e) => tracing::error!(blad = format!("{e:#}"), "nie mogę złożyć stanu okna"),
            Ok(nowy) => {
                let zmiana = {
                    let stary = self.stan.borrow();
                    StanOkna { numer: stary.numer, ..nowy.clone() } != **stary
                };
                if zmiana {
                    self.numer_stanu += 1;
                    self.stan.send_replace(Arc::new(nowy));
                }
            }
        }
    }
}

impl Silnik {
    pub(crate) fn zdarzenie(&self, z: Zdarzenie) {
        let _ = self.0.send(z);
    }
}
