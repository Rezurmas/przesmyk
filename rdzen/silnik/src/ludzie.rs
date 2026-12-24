//! Znajomi: pierwsze spotkanie, ustawienia, usuwanie i łączność. Tu trafia też każde polecenie z głównego okna.

use std::path::PathBuf;

use anyhow::Result;
use baza::{NowaOsoba, Osoba};
use tokio::sync::{mpsc, oneshot};
use wspolne::{
    MINUTA_MS,
    kod::{Kod, Zaproszenie, bez_ogonkow},
    okno::{Etap, Klopot, Laczenie, Polecenie, PowodKonca, Ruch, Strona, Tryb, TypSprawy, Wtyczka, Wynik, ZKarty},
    styki::{Cel, DecyzjaSpotkania, NowyZnajomy, Predkosc, Spotkanie, StanLacza, ZdarzenieSieci, ZdarzenieSpotkania},
};

use crate::{
    DoSystemu,
    kontekst::Kontekst,
    pamiec::{Doglad, Pukanie, Spotkany, nazwa_folderu, nowe_id},
    ruch,
    skutek::{Budzik, Skutek},
    sprawy::nie_zapisane,
    teksty,
    watek::{Watek, Zdarzenie},
};

fn blad(t: impl Into<String>) -> Wynik {
    Wynik { blad: Some(t.into()), ..Default::default() }
}
fn info(t: &str) -> Wynik {
    Wynik { info: Some(t.to_owned()), ..Default::default() }
}

impl Kontekst<'_> {
    /// Ustawia prędkość z ustawień osoby. Kończy też „pełną prędkość”, bo ta jest tylko na jeden plik.
    pub fn predkosc(&mut self, o: &Osoba) {
        self.zrob(Skutek::Predkosc(o.klucz, o.limit_mbit.map_or(Predkosc::Grzeczna, Predkosc::NajwyzejMbit)));
    }

    /// Kontakt znika razem z listami i zgodami, w obie strony. Odebrane pliki zostają na dysku.
    fn usun(&mut self, o: &Osoba) -> Result<()> {
        for p in self.w.otwarte_paczki()?.iter().filter(|p| p.osoba == o.id) {
            self.zrob(Skutek::PorzucPaczke(p.co.nr));
        }
        if self.pam.przebieg.as_ref().is_some_and(|p| p.osoba == o.id) {
            self.zrob(Skutek::ZatrzymajClaude);
            self.zrob(Skutek::Automat);
        }
        for (id, c) in &self.pam.narzedzia {
            if self.w.pytanie(wspolne::okno::Kierunek::Do, o.id, &c.pytanie)?.is_some() {
                self.skutki.push(Skutek::Narzedzie {
                    id: *id,
                    tekst: "Właściciel usunął tę osobę z listy, więc odpowiedzi nie będzie.".into(),
                    blad: false,
                    oddaje: vec![],
                });
            }
        }
        self.w.usun_osobe(o.id)?;
        self.zrob(Skutek::UsunLustro(o.id));
        self.zrob(Skutek::Osoby);
        Ok(())
    }

    /// Zmiana, po której stara zgoda traci ważność. Sieć dowiaduje się, z kim teraz rozmawiać.
    fn wstrzymaj_osobe(&mut self, o: &Osoba, tak: bool) -> Result<()> {
        if o.stop != tak {
            self.w.wstrzymaj(o.id, tak)?;
            self.cofnij_zgode(o.id)?;
            self.zrob(Skutek::Osoby);
        }
        Ok(())
    }

    fn wstrzymaj_wszystkich(&mut self, tak: bool) -> Result<()> {
        if self.pauza()? == tak {
            return Ok(());
        }
        self.w.ustaw("pauza", &tak)?;
        self.w.uniewaznij_zgody()?;
        for o in self.w.osoby()? {
            self.cofnij_zgode(o.id)?;
        }
        self.zrob(Skutek::Osoby);
        self.zrob(Skutek::Automat);
        Ok(())
    }

    fn zapisz_znajomego(&mut self, n: &NowyZnajomy) -> Result<i64> {
        // Ten sam klucz poznany jeszcze raz zaczyna od zera, więc stary kontakt musi po sobie posprzątać
        if let Some(stary) = self.w.osoba_klucza(&n.klucz)? {
            self.usun(&stary)?;
        }
        let id = self.w.dodaj_osobe(&NowaOsoba {
            klucz: n.klucz,
            kod: n.kod.to_string(),
            imie: n.kod.slowa(),
            dom: (&n.dom).into(),
            drzwi: (&n.drzwi).into(),
            przekaznik: n.przekaznik.clone(),
            strona: Strona::Prawa,
            poznany: self.teraz,
        })?;
        self.zrob(Skutek::Osoby);
        let o = self.osoba(id)?;
        self.predkosc(&o);
        Ok(id)
    }
}

impl Watek {
    // ------------------------------------------------------------ łączność

    pub(crate) fn z_sieci(&mut self, z: ZdarzenieSieci) {
        match z {
            ZdarzenieSieci::Lacznosc { kto, stan } => {
                let (byl, byl_wprost) = (self.pam.polaczony(&kto), self.pam.wprost(&kto));
                self.pam.lacza.insert(kto, stan);
                let Ok(Some(o)) = self.baza.widok().osoba_klucza(&kto) else {
                    self.pam.lacza.remove(&kto);
                    return;
                };
                if matches!(stan, StanLacza::Polaczono { .. }) {
                    if !byl {
                        // Nowe połączenie: nie ma na co czekać, zaległe listy ruszają od razu
                        let w = self.pam.wysylanie.entry(o.id).or_default();
                        (w.nie_wczesniej, w.nieudane) = (None, 0);
                        self.rusz(o.id);
                    }
                    if !byl_wprost && self.pam.wprost(&kto) {
                        self.pchnij_paczki(o.id);
                    }
                }
            }
            ZdarzenieSieci::Adres { kto, dom, drzwi, przekaznik } => {
                self.transakcja(|k| k.w.ustaw_adres(&kto, dom, drzwi, przekaznik.as_deref()));
            }
            ZdarzenieSieci::Internet { jest } => self.pam.internet = jest,
            ZdarzenieSieci::Pukanie(s) => self.ktos_puka(s),
            ZdarzenieSieci::Zapora { blokuje } => {
                self.pam.zapora = blokuje;
                self.pam.klopoty.remove("zapora");
                if blokuje {
                    let tekst = format!("{} Listy działają, ale pliki mogą nie ruszyć.", teksty::ZAPORA);
                    self.wykonaj(Skutek::Klopot(Klopot::do_zamkniecia("zapora".into(), None, tekst)));
                }
            }
            ZdarzenieSieci::Przeszkoda { kto, co: Some(co) } => _ = self.pam.przeszkody.insert(kto, co),
            ZdarzenieSieci::Przeszkoda { kto, co: None } => _ = self.pam.przeszkody.remove(&kto),
        }
    }

    // ------------------------------------------------------------ pierwsze spotkanie

    /// Przenosi zdarzenia spotkania do kolejki silnika. Porzucenie wyniku przerywa spotkanie.
    fn dogladaj(&self, id: u64, mut zdarzenia: mpsc::Receiver<ZdarzenieSpotkania>) -> Doglad {
        let u = self.uchwyt.clone();
        Doglad(self.zadanie(async move {
            while let Some(z) = zdarzenia.recv().await {
                let koniec = matches!(z, ZdarzenieSpotkania::Gotowe(_) | ZdarzenieSpotkania::Koniec(_));
                u.zdarzenie(Zdarzenie::Spotkanie { id, z });
                if koniec {
                    return;
                }
            }
            u.zdarzenie(Zdarzenie::Spotkanie { id, z: ZdarzenieSpotkania::Koniec(PowodKonca::Zerwane) });
        }))
    }

    fn polacz(&mut self, wpis: &str) -> Wynik {
        let cel = if Zaproszenie::podobne(wpis) { Zaproszenie::czytaj(wpis).map(Cel::Zaproszenie) } else { Kod::czytaj(wpis).map(Cel::Kod) };
        let cel = match cel {
            Ok(c) => c,
            Err(e) => return blad(e.to_string()),
        };
        let moj = match &cel {
            Cel::Kod(k) => *k == self.konfig.kod,
            Cel::Zaproszenie(z) => z.klucz == self.konfig.klucz,
        };
        if moj {
            return blad("To Twój kod. Wpisz kod drugiej osoby.");
        }
        let osoby = self.baza.widok().osoby().unwrap_or_default();
        let znajomy = osoby.iter().find(|o| match &cel {
            Cel::Kod(k) => o.kod == k.to_string(),
            Cel::Zaproszenie(z) => o.klucz == z.klucz,
        });
        if let Some(o) = znajomy {
            return Wynik { info: Some("Ta osoba już jest na liście.".into()), osoba: Some(o.id), ..Default::default() };
        }
        self.zapukaj(cel);
        Wynik::default()
    }

    fn zapukaj(&mut self, cel: Cel) {
        self.pam.spotkanie = None; // poprzednie spotkanie kończy się, zanim zacznie się następne
        let id = nowe_id();
        let Spotkanie { zdarzenia, decyzje } = self.czesci.siec.zapukaj(cel.clone());
        let (kod, imie) = match &cel {
            Cel::Kod(k) => (k.to_string(), k.slowa()),
            Cel::Zaproszenie(_) => Default::default(), // poznamy, gdy komputer się odezwie
        };
        let doglad = self.dogladaj(id, zdarzenia);
        self.pam.spotkanie = Some(Spotkany { id, doglad, cel: Some(cel), decyzje, klucz: None, osoba: None, laczenie: laczenie(Etap::Szukam, kod, imie) });
    }

    fn ktos_puka(&mut self, s: Spotkanie) {
        let spotkanie = nowe_id();
        let doglad = self.dogladaj(spotkanie, s.zdarzenia);
        let id = -(spotkanie as i64);
        let kiedy = (self.konfig.zegar)();
        self.pam.pukania.push(Pukanie { id, spotkanie, doglad, decyzje: s.decyzje, kto: None, kiedy, odprawione: false });
        self.nastaw(std::time::Duration::from_millis(MINUTA_MS as u64), Budzik::Pukanie(id));
    }

    pub(crate) fn pukanie_minelo(&mut self, id: i64) {
        self.pukanie_klikniete(id, DecyzjaSpotkania::NieTeraz);
    }

    pub(crate) fn pukanie_klikniete(&mut self, id: i64, d: DecyzjaSpotkania) -> Wynik {
        let Some(i) = self.pam.pukania.iter().position(|p| p.id == id && !p.odprawione) else { return Wynik::default() };
        if d != DecyzjaSpotkania::Otworz {
            let p = &mut self.pam.pukania[i];
            let _ = p.decyzje.try_send(DecyzjaSpotkania::NieTeraz);
            p.odprawione = true;
            return Wynik::default();
        }
        if self.pam.spotkanie.as_ref().is_some_and(|s| s.laczenie.etap == Etap::Parowanie) {
            return blad("Najpierw dokończ łączenie, które już trwa.");
        }
        let p = self.pam.pukania.remove(i);
        let _ = p.decyzje.try_send(DecyzjaSpotkania::Otworz);
        let (klucz, kod) = p.kto.clone().map(|(k, kod)| (Some(k), kod)).unwrap_or_default();
        let imie = Kod::czytaj(&kod).map(|k| k.slowa()).unwrap_or_default();
        self.pam.spotkanie = Some(Spotkany {
            id: p.spotkanie,
            doglad: p.doglad,
            cel: None,
            decyzje: p.decyzje,
            klucz,
            osoba: None,
            laczenie: laczenie(Etap::Parowanie, kod, imie),
        });
        self.wykonaj(Skutek::System(DoSystemu::PokazOkno { sprawa: None, odpisz: false }));
        Wynik::default()
    }

    pub(crate) fn spotkanie(&mut self, id: u64, z: ZdarzenieSpotkania) {
        if let Some(i) = self.pam.pukania.iter().position(|p| p.spotkanie == id) {
            return match z {
                ZdarzenieSpotkania::Kto { klucz, kod } => self.wiadomo_kto_puka(i, klucz, kod),
                ZdarzenieSpotkania::Koniec(_) => {
                    self.pam.pukania.remove(i);
                }
                _ => {}
            };
        }
        let Some(s) = self.pam.spotkanie.as_mut().filter(|s| s.id == id) else { return };
        match z {
            ZdarzenieSpotkania::Kto { klucz, kod } => {
                s.klucz = Some(klucz);
                s.laczenie.kod = kod.to_string();
                s.laczenie.imie = kod.slowa();
            }
            ZdarzenieSpotkania::Puka => s.laczenie.etap = Etap::Puka,
            ZdarzenieSpotkania::Porownajcie { wspolny, slowa } => {
                s.laczenie.etap = Etap::Parowanie;
                s.laczenie.wspolny = Some(wspolny);
                s.laczenie.slowa = Some(slowa);
            }
            ZdarzenieSpotkania::DrugaStronaPotwierdzila => s.laczenie.jej = true,
            ZdarzenieSpotkania::Gotowe(n) => {
                // Bez mojego „Zgadza się” nie wolno nikogo zapisać, cokolwiek powie sieć
                if !s.laczenie.moje {
                    self.stan_konca(PowodKonca::Zerwane);
                    return;
                }
                match self.transakcja(|k| k.zapisz_znajomego(&n)) {
                    None => self.stan_konca(PowodKonca::Zerwane),
                    Some(osoba) => {
                        if let Some(s) = &mut self.pam.spotkanie {
                            s.osoba = Some(osoba);
                            s.klucz = Some(n.klucz);
                            s.laczenie.kod = n.kod.to_string();
                            s.laczenie.imie = n.kod.slowa();
                            s.laczenie.etap = Etap::Imie;
                            (s.laczenie.moje, s.laczenie.jej) = (true, true);
                        }
                    }
                }
            }
            // Po zapisaniu kontaktu spotkanie może się już tylko zamknąć
            ZdarzenieSpotkania::Koniec(powod) if s.osoba.is_none() => self.stan_konca(powod),
            ZdarzenieSpotkania::Koniec(_) => {}
        }
    }

    fn stan_konca(&mut self, powod: PowodKonca) {
        if let Some(s) = &mut self.pam.spotkanie
            && s.laczenie.etap != Etap::Stop
        {
            s.laczenie.etap = Etap::Stop;
            s.laczenie.powod = Some(powod);
        }
    }

    fn wiadomo_kto_puka(&mut self, i: usize, klucz: wspolne::Klucz, kod: Kod) {
        // Jedno pukanie naraz od jednej osoby: nowsze zastępuje starsze
        for (j, p) in self.pam.pukania.iter_mut().enumerate() {
            if j != i && p.kto.as_ref().is_some_and(|(k, _)| *k == klucz) {
                let _ = p.decyzje.try_send(DecyzjaSpotkania::NieTeraz);
                p.odprawione = true;
            }
        }
        let p = &mut self.pam.pukania[i];
        p.kto = Some((klucz, kod.to_string()));
        let id = p.id;
        let (tak, nie) = ruch::napisy(TypSprawy::Pukanie);
        let mut karta = crate::paczki::pusta_karta();
        karta.kod = kod.to_string();
        karta.od = kod.to_string();
        karta.pod = "ktoś nowy puka".into();
        karta.tekst = "Otwórz tylko komuś, z kim właśnie rozmawiasz.".into();
        karta.przyciski = vec![
            wspolne::okno::PrzyciskKarty { napis: tak.into(), polecenie: ZKarty::Tak { sprawa: id } },
            wspolne::okno::PrzyciskKarty { napis: nie.into(), polecenie: ZKarty::Nie { sprawa: id } },
        ];
        if self.pam.karta.as_ref().is_none_or(|k| k.sprawa.is_none()) {
            self.na_ekran(karta.clone(), Some(id), None);
            self.wyslij_ruch(Ruch::Puka { strona: Strona::Prawa, kod: kod.to_string(), karta });
        }
    }

    fn decyzja_spotkania(&mut self, zgadza: bool) -> Wynik {
        let Some(s) = self.pam.spotkanie.as_mut().filter(|s| s.laczenie.etap == Etap::Parowanie && s.laczenie.slowa.is_some()) else {
            return Wynik::default();
        };
        let d = if zgadza { DecyzjaSpotkania::Zgadza } else { DecyzjaSpotkania::RozniSie };
        if s.decyzje.try_send(d).is_err() {
            self.stan_konca(PowodKonca::Zerwane);
        } else if zgadza {
            s.laczenie.moje = true;
        } else {
            self.stan_konca(PowodKonca::Rozne);
        }
        Wynik::default()
    }

    fn nazwij(&mut self, wpis: &str, zastap: bool) -> Wynik {
        let Some(id) = self.pam.spotkanie.as_ref().and_then(|s| s.osoba) else { return Wynik::default() };
        let Some(imie) = teksty::imie(wpis) else { return blad("Wpisz imię.") };
        let w = self.transakcja(|k| {
            for o in k.w.osoby()?.iter().filter(|o| o.id != id && bez_ogonkow(&o.imie) == bez_ogonkow(&imie)) {
                if !zastap {
                    return Ok(blad("Masz już kontakt o tym imieniu. To ta sama osoba na innym komputerze?"));
                }
                k.usun(o)?;
            }
            k.w.nazwij(id, &imie)?;
            Ok(Wynik::default())
        });
        let w = w.unwrap_or_else(nie_zapisane);
        if w.blad.is_none()
            && let Some(s) = &mut self.pam.spotkanie
        {
            s.laczenie.imie = imie;
            s.laczenie.etap = Etap::Tryb;
        }
        w
    }

    fn wybierz_tryb(&mut self, tryb: Tryb) -> Wynik {
        let Some(id) = self.pam.spotkanie.as_ref().and_then(|s| s.osoba) else { return Wynik::default() };
        let w = self.ustaw_tryb(id, tryb);
        if w.blad.is_some() {
            return w;
        }
        self.pam.spotkanie = None;
        Wynik { osoba: Some(id), ..Default::default() }
    }

    // ------------------------------------------------------------ ustawienia osoby

    /// Zmiana ustawień jednej osoby w jednej transakcji.
    fn przy_osobie(&mut self, id: i64, f: impl FnOnce(&mut Kontekst, &Osoba) -> Result<Wynik>) -> Wynik {
        self.transakcja(|k| match k.w.osoba(id)? {
            Some(o) => f(k, &o),
            None => Ok(info("Tej osoby nie ma już na liście.")),
        })
        .unwrap_or_else(nie_zapisane)
    }

    fn ustaw_tryb(&mut self, id: i64, tryb: Tryb) -> Wynik {
        self.przy_osobie(id, |k, o| {
            if tryb == Tryb::Sam && o.folder.is_none() {
                return Ok(blad("Najpierw wybierz folder, który Claude może czytać."));
            }
            if tryb != o.tryb {
                k.w.ustaw_tryb(o.id, tryb, o.folder.as_deref())?;
                k.cofnij_zgode(o.id)?;
            }
            Ok(Wynik::default())
        })
    }

    pub(crate) fn wybrano_folder(&mut self, osoba: Option<i64>, folder: PathBuf, odp: oneshot::Sender<Wynik>) {
        let poznawana = self.pam.spotkanie.as_ref().and_then(|s| s.osoba);
        let w = match osoba.or(poznawana) {
            None => Wynik::default(),
            Some(id) => self.przy_osobie(id, |k, o| {
                if o.folder.as_ref() != Some(&folder) {
                    k.w.ustaw_tryb(o.id, o.tryb, Some(&folder))?;
                    k.cofnij_zgode(o.id)?;
                    k.zrob(Skutek::UsunLustro(o.id)); // zostały w nim pliki z poprzedniego folderu
                }
                Ok(Wynik::default())
            }),
        };
        if osoba.is_none()
            && w.blad.is_none()
            && let Some(s) = &mut self.pam.spotkanie
        {
            s.laczenie.folder = Some(nazwa_folderu(&folder));
            s.laczenie.tryb = Tryb::Sam;
        }
        self.odpowiedz_oknu(odp, w);
    }

    // ------------------------------------------------------------ polecenia okna

    pub(crate) fn polecenie(&mut self, p: Polecenie, odp: oneshot::Sender<Wynik>) {
        let w = match p {
            Polecenie::Polacz { wpis } => self.polacz(&wpis),
            Polecenie::ZapukajJeszczeRaz => match self.pam.spotkanie.as_ref().and_then(|s| s.cel.clone()) {
                Some(cel) => {
                    self.zapukaj(cel);
                    Wynik::default()
                }
                None => blad("Poproś drugą osobę, żeby zapukała jeszcze raz."),
            },
            Polecenie::PrzerwijLaczenie => {
                self.pam.spotkanie = None;
                Wynik::default()
            }
            Polecenie::Zgadza => self.decyzja_spotkania(true),
            Polecenie::RozniSie => self.decyzja_spotkania(false),
            Polecenie::Nazwij { imie, zastap } => self.nazwij(&imie, zastap),
            Polecenie::WybierzTryb { tryb } => self.wybierz_tryb(tryb),

            Polecenie::Tryb { osoba, tryb } => self.ustaw_tryb(osoba, tryb),
            Polecenie::WybierzFolder { osoba } => self.system(DoSystemu::WybierzFolder { osoba }),
            Polecenie::Czyta { osoba, tak } => self.przy_osobie(osoba, |k, o| k.w.ustaw_czyta(o.id, tak).map(|_| Wynik::default())),
            Polecenie::Wpuszcza { osoba, tak } => self.przy_osobie(osoba, |k, o| k.w.ustaw_wpuszcza(o.id, tak).map(|_| Wynik::default())),
            Polecenie::Strona { osoba, strona } => self.przy_osobie(osoba, |k, o| k.w.ustaw_strone(o.id, strona).map(|_| Wynik::default())),
            Polecenie::Wstrzymaj { osoba, tak } => self.przy_osobie(osoba, |k, o| {
                k.wstrzymaj_osobe(o, tak)?;
                Ok(info(if tak { "Wstrzymano." } else { "Wznowiono." }))
            }),
            Polecenie::LimitMbit { osoba, mbit } => self.przy_osobie(osoba, |k, o| {
                let mbit = mbit.filter(|m| *m > 0);
                k.w.ustaw_limit_mbit(o.id, mbit)?;
                k.predkosc(&Osoba { limit_mbit: mbit, ..o.clone() });
                Ok(Wynik::default())
            }),
            Polecenie::PelnaPredkosc { osoba } => self.przy_osobie(osoba, |k, o| {
                k.zrob(Skutek::Predkosc(o.klucz, Predkosc::Pelna));
                Ok(info("Ten plik idzie pełną prędkością."))
            }),
            Polecenie::Usun { osoba } => {
                let w = self.przy_osobie(osoba, |k, o| {
                    k.usun(o)?;
                    Ok(info("Usunięto."))
                });
                self.pam.wysylanie.remove(&osoba);
                self.pam.ostatni_ruch.remove(&osoba);
                if self.pam.spotkanie.as_ref().is_some_and(|s| s.osoba == Some(osoba)) {
                    self.pam.spotkanie = None;
                }
                w
            }
            Polecenie::WyslijPlik { osoba, folder } => self.system(DoSystemu::WybierzPliki { osoba, folder }),
            Polecenie::Odebrane { osoba } => self.pokaz_odebrane(osoba),
            Polecenie::Wycofaj { nr } => self.transakcja(|k| k.wycofaj(nr)).unwrap_or_else(nie_zapisane),

            Polecenie::Tak { sprawa } => self.klikniecie(sprawa, true),
            Polecenie::OddajRozmowie { sprawa, rozmowa } => self.oddaj_rozmowie(sprawa, &rozmowa),
            Polecenie::Nie { sprawa } => self.klikniecie(sprawa, false),
            Polecenie::Odpisz { sprawa, tekst } => self.transakcja(|k| k.odpisz(sprawa, tekst)).unwrap_or_else(nie_zapisane),
            Polecenie::RozmowaSprawy { sprawa, rozmowa } => self.wybierz_rozmowe(sprawa, rozmowa),
            Polecenie::Dokad { dokad } => self.ustawienie("dokad", &dokad),

            Polecenie::WstrzymajWszystko { tak } => {
                self.transakcja(|k| k.wstrzymaj_wszystkich(tak))
                    .map_or_else(nie_zapisane, |_| info(if tak { "Wstrzymano wszystkie połączenia." } else { "Wznowiono." }))
            }
            Polecenie::Nowi { tak } => {
                let w = self.ustawienie("nowi", &tak);
                if w.blad.is_none() {
                    self.czesci.siec.przyjmuj_nowych(tak);
                }
                w
            }
            Polecenie::Autostart { tak } => {
                let w = self.ustawienie("autostart", &tak);
                if w.blad.is_none() {
                    self.wykonaj(Skutek::System(DoSystemu::Autostart(tak)));
                }
                w
            }
            Polecenie::DodajWtyczke => self.wtyczka(Some(true)),
            Polecenie::OdlaczWtyczke => self.wtyczka(Some(false)),
            Polecenie::SzukajClaude => self.wtyczka(None),
            Polecenie::KopiujKod => {
                self.wykonaj(Skutek::System(DoSystemu::Kopiuj(self.konfig.kod.to_string())));
                info("Kod skopiowany.")
            }
            Polecenie::KopiujZaproszenie => {
                let z = Zaproszenie { klucz: self.konfig.klucz, drzwi: self.konfig.drzwi };
                self.wykonaj(Skutek::System(DoSystemu::Kopiuj(z.to_string())));
                info("Zaproszenie skopiowane.")
            }
            Polecenie::Klopot { id } => {
                self.pam.klopoty.remove(&id);
                Wynik::default()
            }
            Polecenie::Limity { limity } => self.ustawienie("limity", &limity),
            Polecenie::SkasujHistorie => {
                let w = self.transakcja(|k| k.w.skasuj_historie(k.teraz));
                w.map_or_else(nie_zapisane, |_| info("Historia skasowana."))
            }
            Polecenie::OtworzPort => {
                let siec = self.czesci.siec.clone();
                self.zadanie(async move {
                    let _ = odp.send(if siec.otworz_port().await {
                        info("Router otworzył port.")
                    } else {
                        blad(format!(
                            "Router nie odpowiedział. Możesz to zrobić ręcznie: w jego ustawieniach przekieruj port UDP {} na ten komputer.",
                            siec.port()
                        ))
                    });
                });
                return;
            }
            Polecenie::UkryjOkno => self.system(DoSystemu::UkryjOkno),
            Polecenie::Zakoncz => self.system(DoSystemu::Zakoncz),
        };
        self.odpowiedz_oknu(odp, w);
    }

    pub(crate) fn system(&mut self, d: DoSystemu) -> Wynik {
        self.wykonaj(Skutek::System(d));
        Wynik::default()
    }

    fn ustawienie(&mut self, klucz: &str, wartosc: &impl serde::Serialize) -> Wynik {
        self.transakcja(|k| k.w.ustaw(klucz, wartosc)).map_or_else(nie_zapisane, |_| Wynik::default())
    }

    /// `Some(true)`: dodaj, `Some(false)`: odłącz, `None`: tylko sprawdź, co jest.
    fn wtyczka(&mut self, zmiana: Option<bool>) -> Wynik {
        if self.pam.wtyczka != Some(Wtyczka::Trwa) {
            self.pam.wtyczka = Some(Wtyczka::Trwa);
            let (klod, u) = (self.czesci.klod.clone(), self.uchwyt.clone());
            self.zadanie(async move {
                let wynik = match zmiana {
                    Some(true) => klod.dodaj_wtyczke().await,
                    Some(false) => klod.odlacz_wtyczke().await,
                    None => Ok(()),
                };
                u.zdarzenie(Zdarzenie::Wtyczka { stan: klod.wtyczka().await, blad: wynik.err().map(|e| e.to_string()) });
            });
        }
        Wynik::default()
    }
}

fn laczenie(etap: Etap, kod: String, imie: String) -> Laczenie {
    Laczenie { etap, kod, imie, wspolny: None, slowa: None, moje: false, jej: false, powod: None, tryb: Tryb::Ja, folder: None }
}
