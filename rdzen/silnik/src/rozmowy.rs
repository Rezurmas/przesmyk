//! Otwarte rozmowy Claude Code i dzwonienie do nich.

use anyhow::{Context as _, Result};
use baza::{PaczkaWBazie, Pytanie, StanPytania, WynikPytania};
use tokio::sync::oneshot;
use wspolne::{
    DOBA_MS, MINUTA_MS,
    okno::{Kierunek, TypSprawy},
    rura::{Odpowiedz, Rozmowa, ZdarzenieRozmowy},
};

use crate::{
    kontekst::{Kontekst, TrescSprawy},
    pamiec::Zywa,
    skutek::{Budzik, Skutek},
    teksty,
    watek::{Watek, Zdarzenie},
};

/// W danych sprawy: czeka na człowieka tylko dlatego, że rozmowa była zamknięta. Gdy wróci, sprawa znika sama.
pub const ZAMKNIETA: &str = "zamknięta rozmowa";
/// Tyle dzwonek z pytaniem czeka na koniec pracy Claude'a, i tyle samo mija do ponownego dzwonka.
const CIERPLIWOSC_MS: i64 = MINUTA_MS;

impl Kontekst<'_> {
    /// Wszystko, co ta rozmowa ma do przeczytania.
    pub fn czeka_na(&self, sesja: &str) -> Result<Vec<Pytanie>> {
        let mut w = vec![];
        for p in self.w.otwarte_rozmowy(sesja)? {
            if self.nieprzeczytane(&p)? {
                w.push(p);
            }
        }
        Ok(w)
    }

    fn zdanie_dzwonka(&self, czeka: &[Pytanie]) -> Result<Option<String>> {
        let (mut odpowiedzi, mut bez, mut pytania) = (vec![], vec![], vec![]);
        for p in czeka {
            let imie = self.osoba(p.osoba)?.imie;
            match (p.kierunek, p.wynik) {
                (Kierunek::Od, _) => pytania.push(imie),
                (Kierunek::Do, Some(WynikPytania::Odpowiedz)) => odpowiedzi.push(imie),
                (Kierunek::Do, _) => bez.push(imie),
            }
        }
        Ok(teksty::dzwonek(&odpowiedzi, &bez, &pytania))
    }

    fn rozmowa_zamknieta(&mut self, sesja: &str) -> Result<()> {
        for p in self.w.otwarte_rozmowy(sesja)? {
            match (p.kierunek, p.stan) {
                (Kierunek::Do, StanPytania::Gotowe) => self.bez_rozmowy(&p)?,
                (Kierunek::Od, StanPytania::Rozmowa) => self.na_karte(&p, "Rozmowa zamknęła się, zanim Claude to przeczytał.")?,
                (Kierunek::Od, StanPytania::Oddane) => self.na_karte(&p, "Rozmowa zamknęła się, zanim Claude odpowiedział.")?,
                _ => {}
            }
        }
        Ok(())
    }

    /// Nasze pytanie jest skończone, a rozmowy, która pytała, nie ma. Odpowiedź czeka na człowieka, reszta nikomu się nie przyda.
    pub fn bez_rozmowy(&mut self, p: &Pytanie) -> Result<()> {
        if p.wynik != Some(WynikPytania::Odpowiedz) {
            return self.w.stan_bez_spraw(p.id, StanPytania::Koniec, self.teraz);
        }
        if self.w.sprawa_o(TypSprawy::Odpowiedz, p.osoba, &p.nr)?.is_none() {
            let t = TrescSprawy {
                tekst: p.odpowiedz.clone().unwrap_or_default(),
                pod: Some("Rozmowa, która o to pytała, jest zamknięta.".into()),
                dane: Some(ZAMKNIETA.into()),
            };
            self.nowa_sprawa(TypSprawy::Odpowiedz, p.osoba, p.nr, t)?;
        }
        Ok(())
    }

    /// Rozmowa znów jest otwarta, więc sama odczyta to, co odłożyliśmy pod jej nieobecność.
    fn rozmowa_wrocila(&mut self, sesja: &str) -> Result<()> {
        for p in self.w.otwarte_rozmowy(sesja)?.iter().filter(|p| p.kierunek == Kierunek::Do && p.stan == StanPytania::Gotowe) {
            if let Some(s) = self.w.sprawa_o(TypSprawy::Odpowiedz, p.osoba, &p.nr)?
                && s.dane.as_deref() == Some(ZAMKNIETA)
                && self.osoba(p.osoba)?.czyta
            {
                self.w.usun_sprawe(s.id)?;
                self.zrob(Skutek::Dzwonek(sesja.to_owned()));
            }
        }
        Ok(())
    }

    /// Po starcie programu nie znamy jeszcze żadnej rozmowy. Nic, co przyszło wcześniej, nie może przez to zniknąć z oczu.
    pub fn po_starcie(&mut self) -> Result<Vec<PaczkaWBazie>> {
        for p in self.w.pytania_w_stanie(Kierunek::Do, &[StanPytania::Gotowe])? {
            // Wieść o odmowie poczeka dobę na swoją rozmowę, potem nikomu się nie przyda
            if p.wynik == Some(WynikPytania::Odpowiedz) || p.zmiana < self.teraz - DOBA_MS {
                self.bez_rozmowy(&p)?;
            }
        }
        for p in self.w.pytania_w_stanie(Kierunek::Od, &[StanPytania::Rozmowa])? {
            self.na_karte(&p, "Program uruchomił się od nowa, zanim Claude to przeczytał.")?;
        }
        for p in self.w.pytania_w_stanie(Kierunek::Od, &[StanPytania::Oddane])? {
            // Pytanie zostaje przy swojej rozmowie: jeżeli dalej pracuje, jej odpowiedź wyjdzie normalnie
            self.sprawa_sprawdz(&p)?;
        }
        self.w.otwarte_paczki()
    }
}

impl Watek {
    pub(crate) fn po_starcie(&mut self) -> Result<Vec<PaczkaWBazie>> {
        self.transakcja(|k| k.po_starcie()).context("nie mogę przygotować bazy po starcie, zapis na dysk się nie udał")
    }

    /// Wiadomość z zaczepu wtyczki.
    pub(crate) fn rozmowa(&mut self, r: Rozmowa, odp: oneshot::Sender<Odpowiedz>) {
        let teraz = (self.konfig.zegar)();
        if r.zdarzenie == ZdarzenieRozmowy::Koniec {
            self.zamknieta_rozmowa(&r.sesja);
            // Skończyła się rozmowa, o której nikt nam nie mówił, więc poprzednia nie była tu ostatnia
            if let Some(p) = &r.proces
                && self.pam.skonczone.get(p) != Some(&r.sesja)
            {
                self.pam.skonczone.remove(p);
            }
            return self.wykonaj(Skutek::OdpowiedzZaczepu(odp, None));
        }
        // Gałąź ma nowy numer i całą treść rozmowy, z której wyrosła. Tamtą poznajemy po procesie, także gdy jej koniec
        // przyszedł przed początkiem gałęzi. A gdy jej nie znamy, przyjmujemy, że były w niej cudze słowa
        let galaz = r.zdarzenie == ZdarzenieRozmowy::Start && r.zrodlo.as_deref() == Some("fork");
        let tego = |(s, z): &(&String, &Zywa)| r.proces.is_some() && z.proces == r.proces && **s != r.sesja;
        let mut rodzice: Vec<_> = self.pam.rozmowy.iter().filter(tego).map(|(s, _)| s.clone()).collect();
        // Po /clear i /resume ten sam proces prowadzi już inną rozmowę, a poprzedniej nie ma
        if let Some(p) = &r.proces {
            self.zamkniete_rozmowy(p, Some(&r.sesja));
            let ostatnia = self.pam.skonczone.remove(p);
            if rodzice.is_empty() {
                rodzice.extend(ostatnia.filter(|s| *s != r.sesja));
            }
        }
        let nowa = !self.pam.otwarta(&r.sesja);
        let z = self.pam.rozmowy.entry(r.sesja.clone()).or_insert_with(|| Zywa {
            folder: r.folder.clone().into(),
            skrzynka: None,
            proces: None,
            czlowiek: 0,
            start: teraz,
            zajeta_od: None,
            dzwonione: None,
        });
        z.folder = r.folder.into();
        z.skrzynka = r.skrzynka.or(z.skrzynka.take());
        z.proces = r.proces.or(z.proces.take());
        let pisze_czlowiek = r.zdarzenie == ZdarzenieRozmowy::Wiadomosc && r.czlowiek;
        match r.zdarzenie {
            ZdarzenieRozmowy::Wiadomosc => {
                z.zajeta_od = Some(teraz);
                if r.czlowiek {
                    z.czlowiek = teraz;
                }
            }
            _ => z.zajeta_od = None,
        }
        let dzwonione = z.dzwonione;
        let s = &r.sesja;
        let czeka = self.transakcja(|k| {
            if galaz {
                let mut cudze = rodzice.is_empty();
                for r in &rodzice {
                    cudze |= k.w.czyta_cudze(r)?;
                }
                if cudze {
                    k.w.oznacz_cudze(s, k.teraz)?;
                }
            }
            if nowa {
                k.rozmowa_wrocila(s)?;
            }
            let czeka = k.czeka_na(s)?;
            let zdanie = k.zdanie_dzwonka(&czeka)?;
            // Dzwonek mógł przepaść, więc do wiadomości człowieka dopisujemy jedno zdanie
            let dopisz = zdanie.filter(|_| pisze_czlowiek);
            if r.zdarzenie == ZdarzenieRozmowy::Spokoj && czeka.iter().any(|p| dzwonione.is_none_or(|t| p.zmiana > t)) {
                k.zrob(Skutek::Dzwonek(s.clone()));
            }
            k.zrob(Skutek::OdpowiedzZaczepu(odp, dopisz.clone()));
            Ok(dopisz.is_some())
        });
        if czeka == Some(true)
            && let Some(z) = self.pam.rozmowy.get_mut(s)
        {
            z.dzwonione = Some(teraz);
        }
    }

    /// Zapomina rozmowy, które prowadził ten proces, oprócz podanej. Bez niej zapomina cały proces, bo już go nie ma.
    pub(crate) fn zamkniete_rozmowy(&mut self, proces: &str, oprocz: Option<&str>) {
        let tego = |(s, z): &(&String, &Zywa)| z.proces.as_deref() == Some(proces) && Some(s.as_str()) != oprocz;
        let stare: Vec<_> = self.pam.rozmowy.iter().filter(tego).map(|(s, _)| s.clone()).collect();
        for s in stare {
            self.zamknieta_rozmowa(&s);
        }
        if oprocz.is_none() {
            self.pam.skonczone.remove(proces);
        }
    }

    pub(crate) fn zamknieta_rozmowa(&mut self, sesja: &str) {
        if let Some(z) = self.pam.rozmowy.remove(sesja) {
            if let Some(p) = z.proces {
                self.pam.skonczone.insert(p, sesja.to_owned());
            }
            self.transakcja(|k| k.rozmowa_zamknieta(sesja));
        }
    }

    pub(crate) fn zadzwon(&mut self, sesja: String) {
        let Some((czeka, zdanie)) = self.transakcja(|k| {
            let czeka = k.czeka_na(&sesja)?;
            let zdanie = k.zdanie_dzwonka(&czeka)?;
            Ok((czeka, zdanie))
        }) else {
            return;
        };
        let teraz = (self.konfig.zegar)();
        let Some(z) = self.pam.rozmowy.get_mut(&sesja) else { return };
        // Bez skrzynki nie ma jak zadzwonić. Zdanie dopisze zaczep przy następnej wiadomości człowieka.
        let (Some(zdanie), Some(skrzynka)) = (zdanie, z.skrzynka.clone()) else { return };
        // Dzwonek sprzed chwili obejmuje też nowy list, bo narzędzie oddaje wszystko naraz
        if z.dzwonione.is_some_and(|t| (0..CIERPLIWOSC_MS).contains(&(teraz - t))) {
            return;
        }
        // Cudze pytanie nie wchodzi w środek innej pracy. Odpowiedź tak, bo na nią ta rozmowa czeka.
        let same_pytania = czeka.iter().all(|p| p.kierunek == Kierunek::Od);
        if let Some(od) = z.zajeta_od.filter(|_| same_pytania) {
            let jeszcze = CIERPLIWOSC_MS - (teraz - od).max(0);
            if jeszcze > 0 {
                let za = std::time::Duration::from_millis(jeszcze as u64);
                return self.wykonaj(Skutek::Budzik(za, Budzik::DzwonekPozniej(sesja)));
            }
        }
        z.dzwonione = Some(teraz);
        let (klod, u) = (self.czesci.klod.clone(), self.uchwyt.clone());
        self.zadanie(async move {
            let wynik = klod.zadzwon(skrzynka, zdanie).await;
            u.zdarzenie(Zdarzenie::Zadzwonione { sesja, wynik });
        });
    }
}
