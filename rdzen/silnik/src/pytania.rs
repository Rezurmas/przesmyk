//! Droga pytania i odpowiedzi: od wysłania, przez zgodę, po oddanie właściwej rozmowie.

use anyhow::Result;
use baza::{Osoba, Pytanie, StanPaczki, StanPytania, Wychodzacy, WynikPytania};
use wspolne::{
    Nr,
    okno::{Kierunek, TypSprawy},
    protokol::{Autor, DOSC_LISTOW, Odmowa, Tresc, UOdbiorcy, Zalacznik},
};

use crate::{
    kontekst::{Kontekst, TrescSprawy},
    skutek::Skutek,
    teksty,
};

/// Czy odpowiedź poszła, czy odłożyliśmy ją do decyzji człowieka.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Odeslanie {
    Poszla,
    CzekaNaCzlowieka,
}

impl Kontekst<'_> {
    // ------------------------------------------------------------ nasze pytanie

    /// Zapisuje nasze pytanie. Czeka, aż dołączymy sprawę i pliki, a wypuszcza je `sprobuj_wypuscic`.
    pub fn nowe_nasze(&mut self, osoba: i64, tekst: String, sesja: Option<String>) -> Result<(i64, Nr)> {
        let nr = Nr::losowy();
        let id = self.w.dodaj_pytanie(&Pytanie {
            id: 0,
            nr,
            osoba,
            kierunek: Kierunek::Do,
            kolejny: 0,
            kiedy: self.teraz,
            tekst,
            zalaczniki: vec![],
            stan: StanPytania::Wstrzymane,
            sesja,
            folder: None,
            zgoda: 0,
            wynik: None,
            odpowiedz: None,
            postep: None,
            zmiana: self.teraz,
        })?;
        Ok((id, nr))
    }

    /// Nasze pytanie, na które wciąż czekamy, i to tylko od tej osoby, którą pytaliśmy.
    pub fn nasze_otwarte(&self, osoba: i64, nr: &Nr) -> Result<Option<Pytanie>> {
        Ok(self.w.pytanie(Kierunek::Do, osoba, nr)?.filter(|p| matches!(p.stan, StanPytania::Wychodzi | StanPytania::Dotarlo)))
    }

    /// Wysyła wstrzymane pytanie, gdy nic go już nie trzyma: ani zgoda człowieka, ani spisywanie plików.
    pub fn sprobuj_wypuscic(&mut self, id: i64) -> Result<()> {
        let Some(p) = self.w.pytanie_id(id)?.filter(|p| p.stan == StanPytania::Wstrzymane) else { return Ok(()) };
        for typ in [TypSprawy::Wyslac, TypSprawy::Dosc] {
            if self.w.sprawa_o(typ, p.osoba, &p.nr)?.is_some() {
                return Ok(());
            }
        }
        let paczki = self.w.paczki_pytania(&p.nr)?;
        if paczki.iter().any(|x| x.stan == StanPaczki::Spis) {
            return Ok(());
        }
        let paczki: Vec<_> = paczki.into_iter().filter(|x| x.stan == StanPaczki::Zgoda).collect();
        let zalaczniki: Vec<_> =
            paczki.iter().map(|x| Zalacznik { paczka: x.co.nr, nazwa: x.co.nazwa.clone(), bajty: x.co.bajty }).collect();
        let o = self.osoba(p.osoba)?;
        let czlowiek = self.czlowiek(&o, p.sesja.as_deref());
        self.w.zalaczniki_pytania(p.id, &zalaczniki)?;
        self.w.stan_pytania(p.id, StanPytania::Wychodzi, self.teraz)?;
        let kolejny = self.wyslij(o.id, p.nr, &Tresc::Pytanie { tekst: p.tekst, zalaczniki, czlowiek })?;
        self.w.kolejny_pytania(p.id, kolejny)?;
        self.w.policz_list(o.id, czlowiek, Some(self.teraz))?;
        for x in paczki {
            self.zapowiedz(&x)?;
        }
        Ok(())
    }

    /// Nasze pytanie jest skończone. Wynik dostaje ten, kto pytał: czekające narzędzie, otwarta rozmowa albo człowiek.
    pub fn zakoncz_nasze(&mut self, p: &Pytanie, wynik: WynikPytania, tekst: Option<&str>) -> Result<()> {
        self.w.zakoncz_pytanie(p.id, StanPytania::Gotowe, wynik, tekst, self.teraz)?;
        self.zamknij_paczki(&p.nr, Kierunek::Do, StanPaczki::Wycofana)?;
        let o = self.osoba(p.osoba)?;
        let Some(p) = self.w.pytanie_id(p.id)? else { return Ok(()) };
        let cudze = wynik == WynikPytania::Odpowiedz;
        let narzedzie = self.pam.narzedzia.iter().find(|(_, c)| c.pytanie == p.nr).map(|(id, c)| (*id, c.sesja.clone()));
        if cudze && !o.czyta {
            let t = TrescSprawy { tekst: p.odpowiedz.clone().unwrap_or_default(), ..Default::default() };
            self.nowa_sprawa(TypSprawy::Odpowiedz, p.osoba, p.nr, t)?;
            if let Some((id, _)) = narzedzie {
                self.powiedz(id, teksty::odpowiedz_czeka_na_zgode(&p.nr))?;
            }
        } else if let Some((id, sesja)) = narzedzie {
            self.oddaj_listy(id, &sesja, std::slice::from_ref(&p), 0)?;
        } else {
            self.do_rozmowy(&p)?;
        }
        if !cudze {
            self.zrob(Skutek::Ruch(wspolne::okno::Ruch::Domknij));
        }
        Ok(())
    }

    /// Budzi rozmowę, która pytała. Gdy jest zamknięta, cudza odpowiedź czeka na człowieka, nigdy nie trafia do innej rozmowy.
    pub fn do_rozmowy(&mut self, p: &Pytanie) -> Result<()> {
        match p.sesja.as_deref().filter(|s| self.pam.otwarta(s)) {
            Some(s) => self.zrob(Skutek::Dzwonek(s.to_owned())),
            None => self.bez_rozmowy(p)?,
        }
        Ok(())
    }

    pub fn przyszla_odpowiedz(
        &mut self,
        o: &Osoba,
        na: &Nr,
        tekst: String,
        autor: Autor,
        czlowiek: bool,
        przeciecie: Option<i64>,
    ) -> Result<()> {
        // Druga odpowiedź, odpowiedź na cudze albo wycofane pytanie: potwierdzona, ale bez skutku
        let Some(p) = self.nasze_otwarte(o.id, na)? else { return Ok(()) };
        self.w.usun_wychodzacy(na)?;
        // Słowo drugiej strony, że pisał człowiek, nie zeruje licznika. Zeruje go tylko właściciel tego komputera.
        if !czlowiek {
            self.w.policz_list(o.id, false, None)?;
        }
        self.zakoncz_nasze(&p, WynikPytania::Odpowiedz, Some(&tekst))?;
        let sprawa = self.w.sprawa_o(TypSprawy::Odpowiedz, o.id, na)?.map(|s| s.id);
        let karta = self.karta_odpowiedzi(o, &tekst, autor, sprawa);
        self.zrob(Skutek::Przelot { osoba: o.id, kierunek: Kierunek::Od, karta, przeciecie, sprawa });
        Ok(())
    }

    /// List albo pytanie, które przeleżało tydzień. Człowiek może wysłać je jeszcze raz.
    pub fn sprawa_wygaslego(&mut self, l: &Wychodzacy) -> Result<()> {
        let (nr, tekst) = match &l.tresc {
            Tresc::Odpowiedz { na, tekst, .. } => (*na, tekst.clone()),
            Tresc::Pytanie { tekst, .. } => (l.nr, tekst.clone()),
            Tresc::Paczka(p) => (p.nr, teksty::paczka(&p.nazwa, p.plikow, p.bajty)),
            _ => return Ok(()),
        };
        let t = TrescSprawy {
            tekst,
            pod: Some("Nie doszło przez 7 dni.".into()),
            dane: Some(serde_json::to_string(&l.tresc)?),
        };
        let id = self.nowa_sprawa(TypSprawy::Wygasl, l.osoba, nr, t)?;
        self.zrob(Skutek::Sprawa(id));
        Ok(())
    }

    // ------------------------------------------------------------ pytanie do nas

    pub fn sprawa_pytania(&mut self, p: &Pytanie, pod: Option<&str>) -> Result<i64> {
        let t = TrescSprawy { tekst: p.tekst.clone(), pod: pod.map(str::to_owned), ..Default::default() };
        self.nowa_sprawa(TypSprawy::Pytanie, p.osoba, p.nr, t)
    }

    /// Pytanie wraca do człowieka i od tej chwili żaden Claude na nie nie odpowie bez nowego kliknięcia.
    pub fn na_karte(&mut self, p: &Pytanie, pod: &str) -> Result<()> {
        self.w.stan_pytania(p.id, StanPytania::Czlowiek, self.teraz)?;
        self.w.oddaj_rozmowie(p.id, None)?;
        let id = self.sprawa_pytania(p, Some(pod))?;
        self.zrob(Skutek::Sprawa(id));
        self.postep(p, UOdbiorcy::CzekaNaZgode)
    }

    /// Wysyła odpowiedź na cudze pytanie. Trzynasty list z rzędu bez człowieka zostaje i pyta.
    pub fn odeslij(&mut self, p: &Pytanie, tekst: String, autor: Autor) -> Result<Odeslanie> {
        let o = self.osoba(p.osoba)?;
        let czlowiek = autor == Autor::Czlowiek || self.czlowiek(&o, p.sesja.as_deref());
        let tresc = Tresc::Odpowiedz { na: p.nr, tekst, autor, czlowiek };
        if !czlowiek && o.seria >= DOSC_LISTOW {
            self.odloz_odpowiedz(p, &tresc, TypSprawy::Dosc, teksty::DOSC)?;
            return Ok(Odeslanie::CzekaNaCzlowieka);
        }
        self.wyslij_odpowiedz(p, &tresc)?;
        Ok(Odeslanie::Poszla)
    }

    pub fn odloz_odpowiedz(&mut self, p: &Pytanie, tresc: &Tresc, typ: TypSprawy, pod: &str) -> Result<()> {
        let Tresc::Odpowiedz { tekst, .. } = tresc else { return Ok(()) };
        self.w.stan_pytania(p.id, StanPytania::Odpowiedz, self.teraz)?;
        let t = TrescSprawy { tekst: tekst.clone(), pod: Some(pod.to_owned()), dane: Some(serde_json::to_string(tresc)?) };
        let id = self.nowa_sprawa(typ, p.osoba, p.nr, t)?;
        self.zrob(Skutek::Sprawa(id));
        self.postep(p, UOdbiorcy::CzekaNaZgode)
    }

    pub fn wyslij_odpowiedz(&mut self, p: &Pytanie, tresc: &Tresc) -> Result<()> {
        let Tresc::Odpowiedz { tekst, czlowiek, .. } = tresc else { return Ok(()) };
        self.wyslij(p.osoba, Nr::losowy(), tresc)?;
        self.w.policz_list(p.osoba, *czlowiek, Some(self.teraz))?;
        self.w.usun_postep(p.osoba, &p.nr)?;
        self.w.zakoncz_pytanie(p.id, StanPytania::Koniec, WynikPytania::Odpowiedz, Some(tekst), self.teraz)?;
        Ok(())
    }

    /// Odpowiedzi nie będzie i druga strona ma się o tym dowiedzieć.
    pub fn odmow_odpowiedzi(&mut self, p: &Pytanie, powod: Odmowa) -> Result<()> {
        let wynik = match powod {
            Odmowa::Zakonczona => WynikPytania::Zakonczone,
            Odmowa::Przerwane => WynikPytania::Przerwane,
            Odmowa::Odrzucone | Odmowa::Inna => WynikPytania::Odrzucone,
        };
        self.zapomnij_cudze(p, wynik)?;
        for nr in self.zamknij_paczki(&p.nr, Kierunek::Od, StanPaczki::Odrzucona)? {
            self.zdecyduj(p.osoba, nr, wspolne::protokol::DecyzjaPaczki::Odrzucona)?;
        }
        self.wyslij(p.osoba, Nr::losowy(), &Tresc::Odmowa { na: p.nr, powod })?;
        let o = self.osoba(p.osoba)?;
        self.rusz_kolejke(&o)
    }

    /// Kończy cudze pytanie po naszej stronie i zatrzymuje Claude'a, jeżeli właśnie nad nim pracuje.
    pub fn zapomnij_cudze(&mut self, p: &Pytanie, wynik: WynikPytania) -> Result<()> {
        self.w.usun_postep(p.osoba, &p.nr)?;
        self.w.zakoncz_pytanie(p.id, StanPytania::Koniec, wynik, None, self.teraz)?;
        if matches!(p.stan, StanPytania::Zalaczniki | StanPytania::Czlowiek | StanPytania::Rozmowa | StanPytania::Kolejka) {
            self.w.wyczysc_tresc(p.id)?;
        }
        if self.pam.przebieg.as_ref().is_some_and(|x| x.pytanie == p.id) {
            self.zrob(Skutek::ZatrzymajClaude);
            self.zrob(Skutek::Automat);
        }
        Ok(())
    }
}
