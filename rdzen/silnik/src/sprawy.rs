//! Sprawy, które czekają na człowieka, i to, co robią ich przyciski.

use anyhow::Result;
use baza::{Osoba, Pytanie, SprawaWBazie, StanPaczki, StanPytania, WynikPytania};
use tokio::sync::oneshot;
use wspolne::{
    Nr,
    okno::{Kierunek, Tryb, TypSprawy, Wynik, ZKarty},
    protokol::{Autor, MAX_TEKST, Odmowa, Tresc, UOdbiorcy},
    styki::DecyzjaSpotkania,
};

use crate::{
    DoSystemu,
    automat::Z_KLIKNIECIA,
    kontekst::Kontekst,
    skutek::Skutek,
    watek::Watek,
};

const BRAK_ROZMOWY: &str = "Nie ma otwartej rozmowy Claude Code. Otwórz ją w folderze projektu i kliknij jeszcze raz.";

fn blad(t: &str) -> Result<Wynik> {
    Ok(Wynik { blad: Some(t.to_owned()), ..Default::default() })
}
fn dobrze() -> Result<Wynik> {
    Ok(Wynik::default())
}

impl Kontekst<'_> {
    pub fn tak(&mut self, id: i64) -> Result<Wynik> {
        // Sprawa mogła zniknąć chwilę przed kliknięciem, na przykład druga osoba wycofała pytanie
        let Some(s) = self.w.sprawa(id)? else { return dobrze() };
        let o = self.osoba(s.osoba)?;
        self.kliknal(&o)?;
        match s.typ {
            TypSprawy::Pytanie => self.tak_pytanie(&s, &o),
            TypSprawy::Odpowiedz => self.tak_odpowiedz(&s),
            TypSprawy::Plik => {
                if let Some(p) = self.w.paczka(&s.nr)?.filter(|p| p.stan == StanPaczki::Pyta) {
                    self.wpusc(&p, &o)?;
                }
                dobrze()
            }
            TypSprawy::Dosc | TypSprawy::Wyslac => self.tak_wyslij(&s, &o),
            TypSprawy::Sprawdz => self.tak_sprawdz(&s, &o),
            TypSprawy::Wygasl => self.tak_jeszcze_raz(&s, &o),
            TypSprawy::BezPliku => self.tak_bez_pliku(&s),
            TypSprawy::Pukanie => dobrze(),
        }
    }

    pub fn nie(&mut self, id: i64) -> Result<Wynik> {
        let Some(s) = self.w.sprawa(id)? else { return dobrze() };
        let o = self.osoba(s.osoba)?;
        self.kliknal(&o)?;
        let cudze = self.w.pytanie(Kierunek::Od, o.id, &s.nr)?.filter(|p| p.stan != StanPytania::Koniec);
        let nasze = self.w.pytanie(Kierunek::Do, o.id, &s.nr)?.filter(|p| p.stan != StanPytania::Koniec);
        match (s.typ, cudze, nasze) {
            (TypSprawy::Pytanie, Some(p), _) => self.odmow_odpowiedzi(&p, Odmowa::Odrzucone)?,
            (TypSprawy::Odpowiedz, _, Some(p)) => {
                // Człowiek nie chce, żeby Claude to przeczytał, więc treść znika, a nie tylko przestaje czekać
                self.w.zakoncz_pytanie(p.id, StanPytania::Koniec, WynikPytania::Odrzucone, None, self.teraz)?;
            }
            (TypSprawy::Plik, ..) => {
                if let Some(p) = self.w.paczka(&s.nr)?.filter(|p| p.stan == StanPaczki::Pyta) {
                    self.odrzuc_paczke(&p)?;
                }
            }
            (TypSprawy::Dosc, Some(p), _) => self.odmow_odpowiedzi(&p, Odmowa::Zakonczona)?,
            (TypSprawy::Dosc, _, Some(p)) => self.zakoncz_nasze(&p, WynikPytania::Zakonczone, None)?,
            (TypSprawy::Wyslac, Some(p), _) => self.na_karte(&p, "Odpowiedź Claude'a nie wyszła. Możesz odpisać po swojemu.")?,
            (TypSprawy::Wyslac, _, Some(p)) => self.zakoncz_nasze(&p, WynikPytania::Niewyslane, None)?,
            (TypSprawy::Wyslac, ..) => {
                if self.w.paczka(&s.nr)?.is_some_and(|p| p.kierunek == Kierunek::Do && p.stan.otwarta()) {
                    self.w.stan_paczki(&s.nr, StanPaczki::Wycofana)?;
                    self.zrob(Skutek::PorzucPaczke(s.nr));
                }
            }
            // Rozmowa dalej żyje i może jeszcze odpowiedzieć
            (TypSprawy::Sprawdz, Some(p), _) if p.sesja.as_deref().is_some_and(|x| self.pam.otwarta(x)) => {}
            (TypSprawy::Sprawdz, Some(p), _) => self.odmow_odpowiedzi(&p, Odmowa::Przerwane)?,
            (TypSprawy::BezPliku, _, Some(p)) => self.wycofaj_pytanie(&p)?,
            _ => {}
        }
        self.w.usun_sprawe(id)?;
        dobrze()
    }

    pub fn odpisz(&mut self, id: i64, tekst: String) -> Result<Wynik> {
        if tekst.trim().is_empty() {
            return blad("Napisz coś, zanim wyślesz.");
        }
        if tekst.len() > MAX_TEKST {
            return blad("Ten tekst ma ponad 256 KB. Zapisz go do pliku i wyślij plik.");
        }
        let Some(s) = self.w.sprawa(id)? else { return blad("Tego pytania już nie ma.") };
        let Some(p) = self.w.pytanie(Kierunek::Od, s.osoba, &s.nr)?.filter(|p| p.stan != StanPytania::Koniec) else {
            return blad("Tego pytania już nie ma.");
        };
        let o = self.osoba(s.osoba)?;
        self.kliknal(&o)?;
        self.odeslij(&p, tekst, Autor::Czlowiek)?;
        dobrze()
    }

    /// Rozmowa, która dostanie tę sprawę: wskazana przez człowieka albo domyślna.
    pub fn rozmowa_dla(&self, s: &SprawaWBazie) -> Result<Option<String>> {
        Ok(match s.rozmowa.as_ref().filter(|r| self.pam.otwarta(r)) {
            Some(r) => Some(r.clone()),
            None => self.pam.domyslna_rozmowa(&self.dokad()?),
        })
    }

    fn tak_pytanie(&mut self, s: &SprawaWBazie, o: &Osoba) -> Result<Wynik> {
        let Some(p) = self.w.pytanie(Kierunek::Od, o.id, &s.nr)? else { return dobrze() };
        match p.stan {
            StanPytania::Zalaczniki => blad("Poczekaj, aż dojdą załączniki."),
            StanPytania::Czlowiek => self.oddaj_claude(&p, s, o),
            _ => dobrze(),
        }
    }

    /// W trybie automatycznym pytanie zawsze dostaje ograniczony Claude, także po kliknięciu. W zwykłym otwarta rozmowa.
    fn oddaj_claude(&mut self, p: &Pytanie, s: &SprawaWBazie, o: &Osoba) -> Result<Wynik> {
        if o.tryb == Tryb::Sam && o.folder.is_some() {
            self.w.zgoda_pytania(p.id, o.zgoda, o.folder.as_deref())?;
            self.w.oddaj_rozmowie(p.id, Some(Z_KLIKNIECIA))?;
            self.w.stan_pytania(p.id, StanPytania::Kolejka, self.teraz)?;
            self.zrob(Skutek::Automat);
            return dobrze();
        }
        let Some(sesja) = self.rozmowa_dla(s)? else {
            self.postep(p, UOdbiorcy::CzekaNaRozmowe)?;
            return blad(BRAK_ROZMOWY);
        };
        self.w.stan_pytania(p.id, StanPytania::Rozmowa, self.teraz)?;
        self.w.oddaj_rozmowie(p.id, Some(&sesja))?;
        self.zrob(Skutek::Dzwonek(sesja));
        dobrze()
    }

    fn tak_odpowiedz(&mut self, s: &SprawaWBazie) -> Result<Wynik> {
        let Some(p) = self.w.pytanie(Kierunek::Do, s.osoba, &s.nr)?.filter(|p| p.stan == StanPytania::Gotowe) else { return dobrze() };
        // Najpierw rozmowa, która pytała. Do innej trafia tylko na wyraźne kliknięcie.
        let sesja = match p.sesja.clone().filter(|x| self.pam.otwarta(x)) {
            Some(x) => x,
            None => match self.rozmowa_dla(s)? {
                Some(x) => x,
                None => return blad(BRAK_ROZMOWY),
            },
        };
        self.w.oddaj_rozmowie(p.id, Some(&sesja))?;
        self.w.usun_sprawe(s.id)?;
        self.zrob(Skutek::Dzwonek(sesja));
        dobrze()
    }

    /// „Wyślij” i „Niech piszą dalej”: list, który już leży gotowy, wychodzi.
    fn tak_wyslij(&mut self, s: &SprawaWBazie, o: &Osoba) -> Result<Wynik> {
        self.w.usun_sprawe(s.id)?;
        self.w.zeruj_serie(o.id)?;
        if let Some(p) = self.w.pytanie(Kierunek::Do, o.id, &s.nr)? {
            self.sprobuj_wypuscic(p.id)?;
        } else if let Some(p) = self.w.pytanie(Kierunek::Od, o.id, &s.nr)?.filter(|p| p.stan == StanPytania::Odpowiedz) {
            if let Some(Tresc::Odpowiedz { na, tekst, autor, .. }) = s.dane.as_deref().and_then(|d| serde_json::from_str(d).ok()) {
                self.wyslij_odpowiedz(&p, &Tresc::Odpowiedz { na, tekst, autor, czlowiek: true })?;
            }
        } else if let Some(p) = self.w.paczka(&s.nr)?.filter(|p| p.stan == StanPaczki::Zgoda) {
            // Gdy spis jeszcze trwa, paczka wyjdzie sama, bo sprawy już nie ma
            self.zapowiedz(&p)?;
        }
        dobrze()
    }

    fn tak_sprawdz(&mut self, s: &SprawaWBazie, o: &Osoba) -> Result<Wynik> {
        let Some(p) = self.w.pytanie(Kierunek::Od, o.id, &s.nr)?.filter(|p| p.stan != StanPytania::Koniec) else { return dobrze() };
        self.oddaj_claude(&p, s, o)
    }

    /// Ten sam list z nowym numerem. Stary ogłosiliśmy jako wygasły, więc druga strona już go nie przyjmie.
    fn tak_jeszcze_raz(&mut self, s: &SprawaWBazie, o: &Osoba) -> Result<Wynik> {
        self.w.usun_sprawe(s.id)?;
        match s.dane.as_deref().and_then(|d| serde_json::from_str(d).ok()) {
            Some(Tresc::Pytanie { tekst, .. }) => {
                let stare = self.w.pytanie(Kierunek::Do, o.id, &s.nr)?;
                let nr = Nr::losowy();
                let sesja = stare.and_then(|p| p.sesja);
                let id = self.w.dodaj_pytanie(&Pytanie {
                    id: 0,
                    nr,
                    osoba: o.id,
                    kierunek: Kierunek::Do,
                    kolejny: 0,
                    kiedy: self.teraz,
                    tekst,
                    zalaczniki: vec![],
                    stan: StanPytania::Wstrzymane,
                    sesja: sesja.clone(),
                    folder: None,
                    zgoda: 0,
                    wynik: None,
                    odpowiedz: None,
                    postep: None,
                    zmiana: self.teraz,
                })?;
                for p in self.w.paczki_pytania(&s.nr)?.into_iter().filter(|p| p.kierunek == Kierunek::Do) {
                    self.nowa_paczka(o.id, p.sciezki, Some(nr), sesja.clone())?;
                }
                self.sprobuj_wypuscic(id)?;
            }
            Some(t @ Tresc::Odpowiedz { .. }) => {
                self.wyslij(o.id, Nr::losowy(), &t)?;
                self.w.policz_list(o.id, true, Some(self.teraz))?;
            }
            Some(Tresc::Paczka(p)) => {
                if let Some(p) = self.w.paczka(&p.nr)? {
                    self.nowa_paczka(o.id, p.sciezki, None, p.sesja)?;
                }
            }
            _ => {}
        }
        dobrze()
    }

    /// Druga strona dostaje wiadomość, że odrzuconych plików nie będzie, i pytanie rusza bez nich.
    fn tak_bez_pliku(&mut self, s: &SprawaWBazie) -> Result<Wynik> {
        self.w.usun_sprawe(s.id)?;
        let ktore: Vec<_> = self
            .w
            .paczki_pytania(&s.nr)?
            .iter()
            .filter(|p| p.kierunek == Kierunek::Do && matches!(p.stan, StanPaczki::Odrzucona | StanPaczki::Wycofana | StanPaczki::Wygasla))
            .map(|p| p.co.nr)
            .collect();
        if !ktore.is_empty() {
            self.wyslij(s.osoba, Nr::losowy(), &Tresc::Wycofane { ktore, wygasly: false })?;
        }
        dobrze()
    }

    // ------------------------------------------------------------ wycofywanie

    pub fn wycofaj_pytanie(&mut self, p: &Pytanie) -> Result<()> {
        let wyszlo = p.stan != StanPytania::Wstrzymane;
        self.w.usun_wychodzacy(&p.nr)?;
        let mut ktore = vec![p.nr];
        ktore.extend(self.zamknij_paczki(&p.nr, Kierunek::Do, StanPaczki::Wycofana)?);
        self.zakoncz_nasze(p, WynikPytania::Wycofane, None)?;
        // Mogło dojść, a przepadło tylko potwierdzenie, więc mówimy o tym zawsze
        if wyszlo {
            self.wyslij(p.osoba, Nr::losowy(), &Tresc::Wycofane { ktore, wygasly: false })?;
        }
        Ok(())
    }

    /// Człowiek wycofuje coś z kolejki: pytanie, odpowiedź albo plik, w dowolną stronę.
    pub fn wycofaj(&mut self, nr: Nr) -> Result<Wynik> {
        if let Some(p) = self.w.paczka(&nr)?.filter(|p| p.stan.otwarta()) {
            let o = self.osoba(p.osoba)?;
            self.kliknal(&o)?;
            if p.kierunek == Kierunek::Od {
                self.odrzuc_paczke(&p)?;
                return dobrze();
            }
            self.w.stan_paczki(&nr, StanPaczki::Wycofana)?;
            self.w.usun_wychodzacy(&nr)?;
            self.zrob(Skutek::PorzucPaczke(nr));
            if matches!(p.stan, StanPaczki::Zapowiedziana | StanPaczki::Leci) {
                self.wyslij(o.id, Nr::losowy(), &Tresc::Wycofane { ktore: vec![nr], wygasly: false })?;
            }
            // Pytanie, które czekało już tylko na ten plik, wychodzi bez niego
            if let Some(q) = p.co.do_pytania
                && let Some(q) = self.w.pytanie(Kierunek::Do, o.id, &q)?
            {
                self.sprobuj_wypuscic(q.id)?;
            }
            return dobrze();
        }
        let Some(l) = self.w.wychodzacy(&nr)? else {
            return Ok(Wynik { info: Some("To już doszło.".into()), ..Default::default() });
        };
        let o = self.osoba(l.osoba)?;
        self.kliknal(&o)?;
        match l.tresc {
            Tresc::Pytanie { .. } => {
                if let Some(p) = self.w.pytanie(Kierunek::Do, o.id, &nr)? {
                    self.wycofaj_pytanie(&p)?;
                }
            }
            Tresc::Odpowiedz { na, .. } => {
                self.w.usun_wychodzacy(&nr)?;
                self.wyslij(o.id, Nr::losowy(), &Tresc::Wycofane { ktore: vec![nr], wygasly: false })?;
                if let Some(p) = self.w.pytanie(Kierunek::Od, o.id, &na)? {
                    self.na_karte(&p, "Odpowiedź wycofana, zanim doszła.")?;
                }
            }
            _ => {}
        }
        dobrze()
    }
}

impl Watek {
    /// Kliknięcie przy sprawie. Ujemne numery to pukania, które żyją tylko w pamięci.
    pub(crate) fn klikniecie(&mut self, sprawa: i64, tak: bool) -> Wynik {
        if sprawa < 0 {
            return self.pukanie_klikniete(sprawa, if tak { DecyzjaSpotkania::Otworz } else { DecyzjaSpotkania::NieTeraz });
        }
        self.transakcja(|k| if tak { k.tak(sprawa) } else { k.nie(sprawa) }).unwrap_or_else(nie_zapisane)
    }

    pub(crate) fn oddaj_rozmowie(&mut self, sprawa: i64, sesja: &str) -> Wynik {
        if !self.pam.otwarta(sesja) {
            return Wynik { blad: Some("Ta rozmowa jest już zamknięta. Wybierz inną.".into()), ..Wynik::default() };
        }
        self.transakcja(|k| {
            k.w.rozmowa_sprawy(sprawa, sesja)?;
            k.tak(sprawa)
        }).unwrap_or_else(nie_zapisane)
    }

    pub(crate) fn wybierz_rozmowe(&mut self, sprawa: i64, rozmowa: String) -> Wynik {
        if self.pam.otwarta(&rozmowa) {
            self.transakcja(|k| k.w.rozmowa_sprawy(sprawa, &rozmowa));
        }
        Wynik::default()
    }

    pub(crate) fn z_karty(&mut self, z: ZKarty) {
        // Karcie wolno decydować tylko o tym, co właśnie pokazuje
        let widoczna = |w: &Self, id: i64| w.pam.karta.as_ref().is_some_and(|k| k.sprawa == Some(id));
        match z {
            ZKarty::Tak { sprawa } if widoczna(self, sprawa) => {
                // Ostatnia aktywna rozmowa mogła się zmienić, gdy karta leżała na ekranie.
                let pokazana = self.pam.karta.as_ref().and_then(|k| k.karta.rozmowa.clone());
                let w = if let Some(sesja) = pokazana {
                    if !self.pam.otwarta(&sesja) {
                        self.przerysuj_karte();
                        return;
                    }
                    self.oddaj_rozmowie(sprawa, &sesja)
                } else {
                    self.przerysuj_karte();
                    if self.pam.karta.as_ref().is_some_and(|k| k.karta.rozmowa.is_some()) {
                        return;
                    }
                    let w = self.klikniecie(sprawa, true);
                    if w.blad.as_deref() == Some(BRAK_ROZMOWY) && !self.pam.otwarte().is_empty() {
                        // Rozmowy są, tylko żadna nie jest wskazana. Wybór mieści się w oknie, a na karcie nie.
                        return self.pokaz_w_oknie(sprawa, false);
                    }
                    w
                };
                self.po_kliknieciu(w);
            }
            ZKarty::Nie { sprawa } if widoczna(self, sprawa) => {
                let w = self.klikniecie(sprawa, false);
                self.po_kliknieciu(w);
            }
            ZKarty::RozmowaSprawy { sprawa, rozmowa } if widoczna(self, sprawa) => {
                self.wybierz_rozmowe(sprawa, rozmowa);
                self.przerysuj_karte();
            }
            ZKarty::Pokaz { sprawa, odpisz } => self.pokaz_w_oknie(sprawa, odpisz),
            ZKarty::Zatrzymaj { nr } => {
                if let Some(p) = self.pam.przebieg.as_ref().filter(|p| p.nr == nr).map(|p| p.pytanie) {
                    self.koniec_karty_pytania(&nr);
                    self.transakcja(|k| k.zatrzymaj(p));
                }
            }
            ZKarty::Trzymaj { tak } => self.trzymaj_karte(tak),
            ZKarty::Schowaj => self.zabierz_karte(),
            ZKarty::Tak { .. } | ZKarty::Nie { .. } | ZKarty::RozmowaSprawy { .. } => {}
        }
    }

    fn pokaz_w_oknie(&mut self, sprawa: i64, odpisz: bool) {
        self.zabierz_karte();
        self.wykonaj(Skutek::System(DoSystemu::PokazOkno { sprawa: Some(sprawa), odpisz }));
    }

    pub(crate) fn odpowiedz_oknu(&mut self, odp: oneshot::Sender<Wynik>, w: Wynik) {
        self.wykonaj(Skutek::Wynik(odp, w));
    }
}

pub fn nie_zapisane() -> Wynik {
    Wynik { blad: Some("Nie mogę tego zapisać na dysku. Nic się nie zmieniło.".into()), ..Default::default() }
}
