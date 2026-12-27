//! Ograniczony Claude, który odpowiada sam. Jedno pytanie naraz, za zgodą z numerem i w granicach limitów.

use anyhow::Result;
use baza::{Osoba, Pytanie, StanPytania};
use wspolne::{
    DOBA_MS, GODZINA_MS, Nr,
    okno::{Kierunek, Klopot, Ruch, Tryb, TypSprawy},
    protokol::{Autor, MAX_TEKST, Tresc, UOdbiorcy},
    styki::{BladKlod, Zadanie},
};

use crate::{
    kontekst::{Kontekst, TrescSprawy},
    paczki::pliki_pytania,
    skutek::Skutek,
    teksty,
    watek::Watek,
};

/// Wpis w miejscu rozmowy: człowiek sam kazał o to zapytać, więc licznik automatycznych pytań go nie zatrzymuje.
pub const Z_KLIKNIECIA: &str = "z kliknięcia";

impl Kontekst<'_> {
    /// Zgoda, z którą przyszło pytanie, jest dokładnie tą, która obowiązuje teraz.
    fn zgoda_wazna(&self, p: &Pytanie, o: &Osoba) -> Result<bool> {
        Ok(!o.stop && !self.pauza()? && o.tryb == Tryb::Sam && o.zgoda == p.zgoda && o.folder.is_some() && o.folder == p.folder)
    }

    fn wyczerpany_limit(&self, o: &Osoba) -> Result<Option<String>> {
        let l = self.limity()?;
        let (godzina, _) = self.w.zuzyte(Some(&o.klucz), "claude", self.teraz - GODZINA_MS, self.teraz)?;
        let (doba, _) = self.w.zuzyte(None, "claude", self.teraz - DOBA_MS, self.teraz)?;
        Ok(if doba >= l.na_dobe.into() {
            Some(format!("Wyczerpany limit automatycznych odpowiedzi: {} na dobę od wszystkich.", l.na_dobe))
        } else if godzina >= l.na_godzine.into() {
            Some(format!("Wyczerpany limit automatycznych odpowiedzi: {} na godzinę od tej osoby.", l.na_godzine))
        } else {
            None
        })
    }

    /// Bierze następne pytanie z kolejki. Wołane tylko wtedy, gdy żaden Claude nie pracuje.
    pub fn nastepne_zadanie(&mut self) -> Result<()> {
        // Kto ma „czyta”, choć nikt nie pracuje, temu program padł w trakcie
        for p in self.w.pytania_w_stanie(Kierunek::Od, &[StanPytania::Czyta])? {
            self.nie_wiadomo(&p)?;
        }
        for p in self.w.pytania_w_stanie(Kierunek::Od, &[StanPytania::Kolejka])? {
            let o = self.osoba(p.osoba)?;
            let Some(folder) = o.folder.clone().filter(|_| self.zgoda_wazna(&p, &o).unwrap_or(false)) else {
                self.na_karte(&p, teksty::ZGODA_ZMIENIONA)?;
                continue;
            };
            if p.sesja.as_deref() != Some(Z_KLIKNIECIA)
                && let Some(powod) = self.wyczerpany_limit(&o)?
            {
                self.na_karte(&p, &powod)?;
                continue;
            }
            // Liczy się rozpoczęte, więc także to, które się nie uda
            self.w.zuzyj(&o.klucz, "claude", self.teraz, 1)?;
            self.w.stan_pytania(p.id, StanPytania::Czyta, self.teraz)?;
            self.postep(&p, UOdbiorcy::CzytaClaude)?;
            let zalaczniki = pliki_pytania(self, &p.nr)?;
            self.zrob(Skutek::Claude {
                pytanie: p.id,
                nr: p.nr,
                osoba: o.id,
                zadanie: Zadanie { osoba: o.id, folder, pytanie: p.tekst, zalaczniki },
            });
            return Ok(());
        }
        Ok(())
    }

    /// Program padł, gdy Claude pracował. Nic nie rusza samo, decyduje człowiek.
    fn nie_wiadomo(&mut self, p: &Pytanie) -> Result<()> {
        self.w.stan_pytania(p.id, StanPytania::Czlowiek, self.teraz)?;
        self.w.oddaj_rozmowie(p.id, None)?;
        self.sprawa_sprawdz(p)?;
        self.postep(p, UOdbiorcy::Sprawdz)
    }

    pub fn sprawa_sprawdz(&mut self, p: &Pytanie) -> Result<()> {
        let pod = "Program zamknął się w trakcie odpowiadania. Odpowiedź nie wyszła.";
        let t = TrescSprawy { tekst: p.tekst.clone(), pod: Some(pod.into()), ..Default::default() };
        let id = self.nowa_sprawa(TypSprawy::Sprawdz, p.osoba, p.nr, t)?;
        self.zrob(Skutek::Sprawa(id));
        Ok(())
    }

    /// Zgoda tej osoby się zmieniła. Pytania, które przyszły ze starą, wracają do człowieka jako karty.
    pub fn cofnij_zgode(&mut self, osoba: i64) -> Result<()> {
        for p in self.w.pytania_w_stanie(Kierunek::Od, &[StanPytania::Kolejka, StanPytania::Czyta, StanPytania::Zalaczniki])? {
            if p.osoba != osoba {
                continue;
            }
            if self.pam.przebieg.as_ref().is_some_and(|x| x.pytanie == p.id) {
                self.zrob(Skutek::ZatrzymajClaude);
                self.zrob(Skutek::Automat);
            }
            self.zabierz_claude(&p, teksty::ZGODA_ZMIENIONA)?;
        }
        Ok(())
    }

    /// Pytanie, które miał dostać ograniczony Claude, wraca do człowieka. Bez folderu nie ruszy samo także wtedy, gdy dojdą załączniki.
    fn zabierz_claude(&mut self, p: &Pytanie, pod: &str) -> Result<()> {
        if p.stan != StanPytania::Zalaczniki {
            return self.na_karte(p, pod);
        }
        if p.folder.is_some() {
            self.w.zgoda_pytania(p.id, p.zgoda, None)?;
            let id = self.sprawa_pytania(p, Some(pod))?;
            self.zrob(Skutek::Sprawa(id));
        }
        Ok(())
    }

    fn odpowiedz_claude(&mut self, id: i64, wynik: Result<String, BladKlod>) -> Result<()> {
        let Some(p) = self.w.pytanie_id(id)?.filter(|p| p.stan == StanPytania::Czyta) else { return Ok(()) };
        let o = self.osoba(p.osoba)?;
        self.zrob(Skutek::Ruch(Ruch::Domknij));
        if !self.zgoda_wazna(&p, &o)? {
            return self.na_karte(&p, teksty::ZGODA_ZMIENIONA);
        }
        // Tekst czeka na człowieka, więc gdy wyjdzie, będzie to już jego decyzja
        let wstrzymana = |tekst| Tresc::Odpowiedz { na: p.nr, tekst, autor: Autor::Claude, czlowiek: true };
        match wynik {
            Ok(t) if t.trim().is_empty() => self.na_karte(&p, "Claude nic nie odpowiedział."),
            Ok(t) if t.len() > MAX_TEKST => self.na_karte(&p, "Odpowiedź Claude'a miała ponad 256 KB, więc nie wyszła."),
            Ok(t) if self.klod.podejrzane(&t) => {
                self.odloz_odpowiedz(&p, &wstrzymana(t), TypSprawy::Wyslac, "W odpowiedzi jest coś, co wygląda na hasło albo klucz.")
            }
            Ok(t) => self.odeslij(&p, t, Autor::Claude).map(|_| ()),
            Err(BladKlod::Wyciek { tekst }) => {
                let pod = "Ktoś próbował wyciągnąć ukryte dane Twojego konta. Tutaj są już wycięte.";
                self.odloz_odpowiedz(&p, &wstrzymana(tekst), TypSprawy::Wyslac, pod)
            }
            Err(e) => {
                if e == BladKlod::Limit {
                    let tekst = "Skończył się Twój limit Claude'a. Pytania poczekają na Ciebie.".to_owned();
                    self.zrob(Skutek::Klopot(Klopot::programu("claude", tekst)));
                }
                self.na_karte(&p, &e.to_string())
            }
        }
    }

    /// Pytanie, na które odpowie ograniczony Claude: teraz, gdy przyjdzie jego kolej albo gdy dojdą załączniki.
    pub fn dla_claude(&self, nr: &Nr) -> Result<Vec<Pytanie>> {
        let mut p = self.w.pytania_w_stanie(Kierunek::Od, &[StanPytania::Czyta, StanPytania::Kolejka, StanPytania::Zalaczniki])?;
        p.retain(|p| p.nr == *nr && p.folder.is_some());
        Ok(p)
    }

    /// Człowiek nacisnął „Zatrzymaj”. Claude mógł jeszcze nie zacząć, bo pytanie czeka na swoją kolej albo na pliki.
    pub fn zatrzymaj(&mut self, nr: &Nr) -> Result<()> {
        for p in self.dla_claude(nr)? {
            let o = self.osoba(p.osoba)?;
            self.kliknal(&o)?;
            self.zabierz_claude(&p, "Claude zatrzymany. Nic nie wyszło.")?;
            if p.stan == StanPytania::Czyta {
                self.zrob(Skutek::ZatrzymajClaude);
                self.zrob(Skutek::Automat);
            }
        }
        Ok(())
    }
}

impl Watek {
    pub(crate) fn claude_skonczyl(&mut self, przebieg: u64, wynik: Result<String, BladKlod>) {
        // Wynik zatrzymanego albo poprzedniego zadania nikogo już nie obchodzi
        let Some(p) = self.pam.przebieg.take_if(|p| p.id == przebieg) else { return };
        if wynik.is_ok() {
            self.pam.klopoty.remove("claude");
        }
        self.transakcja(|k| k.odpowiedz_claude(p.pytanie, wynik));
        self.wykonaj(Skutek::Automat);
    }
}
