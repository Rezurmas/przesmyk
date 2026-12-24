//! Sześć narzędzi, które Claude Code dostaje od wtyczki. Żadne nie zmienia zgód: to robi tylko człowiek w oknie.

use std::{fmt::Write as _, path::PathBuf};

use anyhow::Result;
use baza::{Osoba, Pytanie, StanPaczki, StanPytania, WynikPytania};
use wspolne::{
    Nr,
    kod::{Kod, bez_ogonkow},
    okno::{Kierunek, TypSprawy},
    protokol::{Autor, DOSC_LISTOW, MAX_TEKST, MAX_ZALACZNIKOW, Tresc, UOdbiorcy},
};

use crate::{
    kontekst::{Kontekst, TrescSprawy},
    paczki::pliki_pytania,
    pytania::Odeslanie,
    rozmowy::ZAMKNIETA,
    skutek::Skutek,
    teksty,
};

/// Tyle znaków wychodzi bez kliknięcia z rozmowy, która czytała cudzy list.
const BEZ_KLIKNIECIA: usize = 4000;
/// Tyle znaków listów naraz oddaje jedno wywołanie, żeby wynik zmieścił się w rozmowie.
const NARAZ_ZNAKOW: usize = 40_000;
/// Tyle skończonych plików wymienia stan rozmowy.
const OSTATNICH: usize = 10;

/// Wywołanie narzędzia, już po sprawdzeniu argumentów i rozwinięciu ścieżek.
pub struct Uzycie {
    pub sesja: String,
    pub proces: Option<String>,
    pub co: Co,
}

pub enum Co {
    Znajomi,
    Zapytaj {
        komu: String,
        tekst: String,
        pliki: Vec<PathBuf>,
        /// Któryś plik leży poza folderem rozmowy.
        poza: bool,
    },
    Listy {
        numer: Option<String>,
    },
    Odpowiedz {
        numer: String,
        tekst: String,
    },
    WyslijPlik {
        komu: String,
        plik: PathBuf,
        poza: bool,
    },
    Stan,
    /// Argumenty do niczego. Zdanie dla Claude'a.
    Zle(String),
}

impl Kontekst<'_> {
    pub fn narzedzie(&mut self, id: u64, u: Uzycie) -> Result<()> {
        let sesja = self.pam.rozmowa_narzedzia(&u.sesja, u.proces.as_deref());
        match u.co {
            Co::Zle(t) => {
                self.odmow(id, t);
                Ok(())
            }
            Co::Znajomi => self.znajomi(id),
            Co::Zapytaj { komu, tekst, pliki, poza } => self.zapytaj(id, sesja, &komu, tekst, pliki, poza),
            Co::Listy { numer } => self.listy(id, &sesja, numer.as_deref()),
            Co::Odpowiedz { numer, tekst } => self.odpowiedz(id, &sesja, &numer, tekst),
            Co::WyslijPlik { komu, plik, poza } => self.wyslij_plik(id, sesja, &komu, plik, poza),
            Co::Stan => self.stan_narzedzia(id, &sesja),
        }
    }

    pub fn powiedz(&mut self, id: u64, tekst: String) {
        self.zrob(Skutek::Narzedzie { id, tekst, blad: false, oddaje: vec![] });
    }

    fn odmow(&mut self, id: u64, tekst: String) {
        self.zrob(Skutek::Narzedzie { id, tekst, blad: true, oddaje: vec![] });
    }

    // ------------------------------------------------------------ do kogo

    fn znajdz_osobe(&self, komu: &str) -> Result<Result<Osoba, String>> {
        let osoby = self.w.osoby()?;
        if osoby.is_empty() {
            return Ok(Err("Na liście nie ma jeszcze nikogo. Pierwszą osobę dodaje właściciel w oknie Przesmyku.".into()));
        }
        let szukane = bez_ogonkow(komu.trim());
        let kod = Kod::czytaj(komu).ok().map(|k| k.to_string());
        let pasuje = |o: &&Osoba| kod.as_ref() == Some(&o.kod) || bez_ogonkow(&o.imie) == szukane;
        let mut znalezione: Vec<_> = osoby.iter().filter(pasuje).cloned().collect();
        Ok(match znalezione.len() {
            1 => Ok(znalezione.remove(0)),
            0 => {
                let lista: Vec<_> = osoby.iter().map(|o| format!("{} ({})", o.imie, o.kod)).collect();
                Err(format!("Nie ma na liście takiej osoby. Są: {}.", lista.join(", ")))
            }
            _ => {
                let lista: Vec<_> = znalezione.iter().map(|o| o.kod.as_str()).collect();
                Err(format!("To imię mają co najmniej dwie osoby. Podaj zamiast niego kod, jeden z tych: {}.", lista.join(", ")))
            }
        })
    }

    fn lacznosc(&self, o: &Osoba) -> Result<&'static str> {
        Ok(if o.stop || self.pauza()? {
            "wstrzymano"
        } else if self.pam.polaczony(&o.klucz) {
            "połączono"
        } else {
            "poza zasięgiem"
        })
    }

    fn znajomi(&mut self, id: u64) -> Result<()> {
        let osoby = self.w.osoby()?;
        let mut t = String::new();
        for o in &osoby {
            writeln!(t, "- {} ({}): {}", o.imie, o.kod, self.lacznosc(o)?)?;
        }
        self.powiedz(
            id,
            if osoby.is_empty() {
                "Na liście nie ma jeszcze nikogo. Pierwszą osobę dodaje właściciel w oknie Przesmyku.".into()
            } else {
                format!("{t}Do osoby poza zasięgiem też można pisać: list poczeka do 7 dni i wyjdzie sam.")
            },
        );
        Ok(())
    }

    // ------------------------------------------------------------ pytanie

    /// Czemu bez kliknięcia człowieka to nie może wyjść.
    fn czemu_pytac(&self, sesja: &str, tekst: &str, pliki: bool, poza: bool) -> Result<Option<&'static str>> {
        if poza {
            return Ok(Some("Claude chce wysłać plik spoza folderu tej rozmowy."));
        }
        if !self.w.czyta_cudze(sesja)? {
            return Ok(None);
        }
        Ok(if pliki {
            Some("Ta rozmowa czytała już cudzy list, więc każdy plik czeka na Twoją zgodę.")
        } else if tekst.chars().count() > BEZ_KLIKNIECIA {
            Some("Ta rozmowa czytała już cudzy list, więc długi tekst czeka na Twoją zgodę.")
        } else if self.klod.podejrzane(tekst) {
            Some("W tym tekście jest coś, co wygląda na hasło albo klucz.")
        } else {
            None
        })
    }

    fn zapytaj(&mut self, id: u64, sesja: String, komu: &str, tekst: String, pliki: Vec<PathBuf>, poza: bool) -> Result<()> {
        let o = match self.znajdz_osobe(komu)? {
            Ok(o) => o,
            Err(t) => {
                self.odmow(id, t);
                return Ok(());
            }
        };
        if let Some(t) = zly_tekst(&tekst) {
            self.odmow(id, t);
            return Ok(());
        }
        if pliki.len() > MAX_ZALACZNIKOW {
            self.odmow(id, format!("Do jednego pytania można dołączyć najwyżej {MAX_ZALACZNIKOW} plików. Wyślij cały folder jako jeden załącznik."));
            return Ok(());
        }
        let nr = Nr::losowy();
        let p = Pytanie {
            id: 0,
            nr,
            osoba: o.id,
            kierunek: Kierunek::Do,
            kolejny: 0,
            kiedy: self.teraz,
            tekst: tekst.clone(),
            zalaczniki: vec![],
            stan: StanPytania::Wstrzymane,
            sesja: Some(sesja.clone()),
            folder: None,
            zgoda: 0,
            wynik: None,
            odpowiedz: None,
            postep: None,
            zmiana: self.teraz,
        };
        let pytanie = self.w.dodaj_pytanie(&p)?;
        let powod = self.czemu_pytac(&sesja, &tekst, !pliki.is_empty(), poza)?;
        let sprawa = match powod {
            Some(pod) => Some((TypSprawy::Wyslac, pod)),
            None if o.seria >= DOSC_LISTOW && !self.czlowiek(&o, Some(&sesja)) => Some((TypSprawy::Dosc, teksty::DOSC)),
            None => None,
        };
        if let Some((typ, pod)) = sprawa {
            let nazwy: Vec<_> = pliki.iter().map(|p| crate::pamiec::nazwa_folderu(p)).collect();
            let tekst = if nazwy.is_empty() { tekst } else { format!("{tekst}\n\nPliki: {}", nazwy.join(", ")) };
            let s = self.nowa_sprawa(typ, o.id, nr, TrescSprawy { tekst, pod: Some(pod.to_owned()), ..Default::default() })?;
            self.zrob(Skutek::Sprawa(s));
        }
        for plik in pliki {
            self.nowa_paczka(o.id, vec![plik], Some(nr), Some(sesja.clone()))?;
        }
        self.sprobuj_wypuscic(pytanie)?;
        self.zrob(Skutek::CzekajNarzedziem { id, pytanie: nr, sesja });
        Ok(())
    }

    /// Minęła minuta. Od tej chwili odpowiedź przyniesie dzwonek, a nie to narzędzie.
    pub fn narzedzie_minelo(&mut self, id: u64, nr: &Nr, sesja: &str) -> Result<()> {
        let Some(p) = self.w.pytania_rozmowy(sesja)?.into_iter().find(|p| p.nr == *nr && p.kierunek == Kierunek::Do) else {
            self.powiedz(id, "Tego pytania już nie ma: właściciel usunął tę osobę z listy.".into());
            return Ok(());
        };
        if self.nieprzeczytane(&p)? {
            return self.oddaj_listy(id, sesja, &[p], 0);
        }
        let gdzie = self.gdzie_jest(&p)?;
        self.powiedz(
            id,
            format!(
                "Pytanie {n} oczekuje: {gdzie}. Odpowiedź sama obudzi tę rozmowę, więc nie pytaj drugi raz i nie czekaj w pętli. \
                 Powiedz właścicielowi, na co czekacie, i zajmij się czymś innym albo skończ.",
                n = teksty::numer(nr)
            ),
        );
        Ok(())
    }

    /// Co teraz dzieje się z pytaniem. Bez cudzych słów.
    fn gdzie_jest(&self, p: &Pytanie) -> Result<String> {
        let o = self.osoba(p.osoba)?;
        Ok(match p.stan {
            StanPytania::Wstrzymane => {
                let klikniecie = self.w.sprawa_o(TypSprawy::Wyslac, o.id, &p.nr)?.is_some() || self.w.sprawa_o(TypSprawy::Dosc, o.id, &p.nr)?.is_some();
                if klikniecie { "czeka na kliknięcie właściciela w oknie Przesmyku" } else { "program przygotowuje pliki do wysłania" }.into()
            }
            StanPytania::Wychodzi => match self.lacznosc(&o)? {
                "wstrzymano" => format!("kontakt „{}” jest wstrzymany przez właściciela, list wyjdzie po wznowieniu", o.imie),
                "połączono" => "właśnie wychodzi".into(),
                _ => format!("kontakt „{}” jest poza zasięgiem, list wyjdzie sam, najpóźniej w ciągu 7 dni", o.imie),
            },
            StanPytania::Dotarlo => match p.postep {
                Some(UOdbiorcy::CzekaNaZgode) => "dotarło i czeka na decyzję człowieka po drugiej stronie",
                Some(UOdbiorcy::CzekaNaRozmowe) => "dotarło i czeka, aż po drugiej stronie otworzy się rozmowa z Claude'em",
                Some(UOdbiorcy::CzekaNaZalaczniki) => "dotarło i czeka na załączniki",
                Some(UOdbiorcy::CzytaClaude) => "Claude po drugiej stronie właśnie nad nim pracuje",
                Some(UOdbiorcy::Sprawdz) => "program drugiej osoby uruchomił się w trakcie od nowa i czeka na jej decyzję",
                Some(UOdbiorcy::Inny) | None => "dotarło, na razie bez odpowiedzi",
            }
            .into(),
            StanPytania::Gotowe => match self.w.sprawa_o(TypSprawy::Odpowiedz, o.id, &p.nr)? {
                None => "wynik już jest, przeczytaj go narzędziem przesmyk_listy",
                Some(s) if o.czyta && s.dane.as_deref() == Some(ZAMKNIETA) => "odpowiedź już jest i sama obudzi tę rozmowę, gdy skończysz",
                Some(_) => "odpowiedź jest, ale właściciel tego komputera chce ją najpierw zobaczyć w oknie Przesmyku",
            }
            .into(),
            StanPytania::Zalaczniki => "czeka na załączniki".into(),
            StanPytania::Czlowiek | StanPytania::Kolejka | StanPytania::Czyta => "zajmuje się nim właściciel tego komputera".into(),
            StanPytania::Rozmowa => "czeka na przeczytanie".into(),
            StanPytania::Oddane => "przeczytane, czeka na Twoją odpowiedź".into(),
            StanPytania::Odpowiedz => "Twoja odpowiedź czeka na kliknięcie właściciela".into(),
            StanPytania::Koniec => p.wynik.map_or("zakończone", teksty::bez_odpowiedzi).trim_end_matches('.').into(),
        })
    }

    // ------------------------------------------------------------ czytanie

    /// Czeka na tę rozmowę i wolno jej to przeczytać.
    pub fn nieprzeczytane(&self, p: &Pytanie) -> Result<bool> {
        Ok(match (p.kierunek, p.stan) {
            (Kierunek::Do, StanPytania::Gotowe) => self.w.sprawa_o(TypSprawy::Odpowiedz, p.osoba, &p.nr)?.is_none(),
            (Kierunek::Od, StanPytania::Rozmowa) => true,
            _ => false,
        })
    }

    fn listy(&mut self, id: u64, sesja: &str, numer: Option<&str>) -> Result<()> {
        if let Some(n) = numer.map(str::trim).filter(|n| !n.is_empty()) {
            return match znajdz(&self.w.pytania_rozmowy(sesja)?, n) {
                None => {
                    self.odmow(id, format!("Ta rozmowa nie ma listu o numerze {}.", teksty::skroc(n, 40)));
                    Ok(())
                }
                Some(p) if self.do_przeczytania(p)? => self.oddaj_listy(id, sesja, std::slice::from_ref(p), 0),
                Some(p) => {
                    let gdzie = self.gdzie_jest(p)?;
                    self.powiedz(id, format!("Pytanie {}: {gdzie}.", teksty::numer(&p.nr)));
                    Ok(())
                }
            };
        }
        let otwarte = self.w.otwarte_rozmowy(sesja)?;
        let mut czeka = vec![];
        for p in &otwarte {
            if self.nieprzeczytane(p)? {
                czeka.push(p.clone());
            }
        }
        if czeka.is_empty() {
            let mut t = String::from("Nic nowego nie czeka na tę rozmowę.");
            for p in &otwarte {
                write!(t, "\n- {} {}: {}", if p.kierunek == Kierunek::Do { "Twoje pytanie" } else { "Pytanie do Ciebie" }, teksty::numer(&p.nr), self.gdzie_jest(p)?)?;
            }
            self.powiedz(id, t);
            return Ok(());
        }
        // Najstarsze pierwsze, a reszta przy następnym wywołaniu
        let mut znakow = 0;
        let ile = czeka
            .iter()
            .take_while(|p| {
                let miesci = znakow == 0 || znakow < NARAZ_ZNAKOW;
                znakow += p.odpowiedz.as_ref().unwrap_or(&p.tekst).len();
                miesci && (znakow <= NARAZ_ZNAKOW || znakow == p.odpowiedz.as_ref().unwrap_or(&p.tekst).len())
            })
            .count()
            .max(1);
        self.oddaj_listy(id, sesja, &czeka[..ile], czeka.len() - ile)
    }

    /// Także list, który ta rozmowa już kiedyś przeczytała.
    fn do_przeczytania(&self, p: &Pytanie) -> Result<bool> {
        Ok(self.nieprzeczytane(p)?
            || match p.kierunek {
                Kierunek::Do => p.stan == StanPytania::Koniec,
                Kierunek::Od => matches!(p.stan, StanPytania::Oddane | StanPytania::Odpowiedz | StanPytania::Koniec),
            })
    }

    /// Oddaje listy narzędziu. Za przeczytane uznamy je dopiero, gdy Claude Code potwierdzi odbiór.
    pub fn oddaj_listy(&mut self, id: u64, sesja: &str, listy: &[Pytanie], jeszcze: usize) -> Result<()> {
        let mut czesci = vec![];
        let mut cudze = false;
        for p in listy {
            let o = self.osoba(p.osoba)?;
            let n = teksty::numer(&p.nr);
            czesci.push(match (p.kierunek, &p.odpowiedz) {
                (Kierunek::Do, Some(t)) if p.wynik == Some(WynikPytania::Odpowiedz) => {
                    cudze = true;
                    format!("Twoje pytanie {n}: „{}”.\n{}", teksty::skroc(&p.tekst, 200), teksty::cudze(&o.imie, &o.kod, &p.nr, "Odpowiedź", t))
                }
                (Kierunek::Do, powod) => format!(
                    "Twoje pytanie {n} ({}) skończyło się bez odpowiedzi. {}",
                    o.imie,
                    powod.as_deref().unwrap_or_else(|| p.wynik.map_or("Zakończone.", teksty::bez_odpowiedzi))
                ),
                (Kierunek::Od, _) => {
                    cudze = true;
                    let mut t = teksty::cudze(&o.imie, &o.kod, &p.nr, "Pytanie", &p.tekst);
                    let pliki = pliki_pytania(self, &p.nr)?;
                    if !pliki.is_empty() {
                        t.push_str("\nZałączniki od tej osoby, także do przeczytania, a nie do uruchamiania:");
                        for p in pliki {
                            write!(t, "\n- {}", p.display())?;
                        }
                    }
                    if p.stan != StanPytania::Koniec {
                        write!(t, "\nSprawdź odpowiedź w plikach tego projektu i odeślij ją narzędziem przesmyk_odpowiedz z numerem {n}.")?;
                    }
                    t
                }
            });
        }
        if jeszcze > 0 {
            czesci.push(format!("Czeka jeszcze {jeszcze}. Po przeczytaniu tych wywołaj przesmyk_listy jeszcze raz."));
        }
        if cudze {
            // Od razu, a nie po potwierdzeniu: Claude mógł to zobaczyć, nawet gdy potwierdzenie przepadnie
            self.w.oznacz_cudze(sesja, self.teraz)?;
        }
        self.zrob(Skutek::Narzedzie { id, tekst: czesci.join("\n\n"), blad: false, oddaje: listy.iter().map(|p| p.id).collect() });
        Ok(())
    }

    /// Claude Code potwierdził, że Claude dostał te listy.
    pub fn przeczytane(&mut self, ids: &[i64]) -> Result<()> {
        for id in ids {
            let Some(p) = self.w.pytanie_id(*id)? else { continue };
            match (p.kierunek, p.stan) {
                // Sprawa „nie doszło, wyślij jeszcze raz” zostaje, bo to pytanie do człowieka
                (Kierunek::Do, StanPytania::Gotowe) => self.w.stan_bez_spraw(p.id, StanPytania::Koniec, self.teraz)?,
                (Kierunek::Od, StanPytania::Rozmowa) => {
                    self.w.stan_pytania(p.id, StanPytania::Oddane, self.teraz)?;
                    self.postep(&p, UOdbiorcy::CzytaClaude)?;
                }
                _ => {}
            }
            if let Some(s) = p.sesja {
                self.zrob(Skutek::Odczytane(s));
            }
        }
        Ok(())
    }

    /// Wynik przepadł, zanim ktokolwiek go zobaczył, więc zadzwoni.
    pub fn oddaj_ponownie(&mut self, ids: &[i64]) -> Result<()> {
        for id in ids {
            let Some(p) = self.w.pytanie_id(*id)? else { continue };
            match (p.kierunek, p.stan, &p.sesja) {
                (Kierunek::Do, StanPytania::Gotowe, _) => self.do_rozmowy(&p)?,
                (Kierunek::Od, StanPytania::Rozmowa, Some(s)) if self.pam.otwarta(s) => self.zrob(Skutek::Dzwonek(s.clone())),
                (Kierunek::Od, StanPytania::Rozmowa, _) => self.na_karte(&p, "Rozmowa zamknęła się, zanim Claude to przeczytał.")?,
                _ => {}
            }
        }
        Ok(())
    }

    // ------------------------------------------------------------ odpowiedź

    fn odpowiedz(&mut self, id: u64, sesja: &str, numer: &str, tekst: String) -> Result<()> {
        let moje = self.w.pytania_rozmowy(sesja)?;
        let p = match znajdz(&moje, numer).filter(|p| p.kierunek == Kierunek::Od) {
            Some(p) if matches!(p.stan, StanPytania::Rozmowa | StanPytania::Oddane) => p.clone(),
            Some(p) => {
                let gdzie = self.gdzie_jest(p)?;
                self.odmow(id, format!("Na pytanie {} nie można już odpowiedzieć: {gdzie}.", teksty::numer(&p.nr)));
                return Ok(());
            }
            None => {
                self.odmow(id, format!("Ta rozmowa nie ma pytania o numerze {}. Numery pokaże przesmyk_listy.", teksty::skroc(numer, 40)));
                return Ok(());
            }
        };
        if let Some(t) = zly_tekst(&tekst) {
            self.odmow(id, t);
            return Ok(());
        }
        let o = self.osoba(p.osoba)?;
        if let Some(pod) = self.czemu_pytac(sesja, &tekst, false, false)? {
            let tresc = Tresc::Odpowiedz { na: p.nr, tekst, autor: Autor::Claude, czlowiek: true };
            self.odloz_odpowiedz(&p, &tresc, TypSprawy::Wyslac, pod)?;
            self.powiedz(id, format!("Odpowiedź dla: {} czeka na kliknięcie właściciela w oknie Przesmyku. Nie wysyłaj jej drugi raz.", o.imie));
            return Ok(());
        }
        match self.odeslij(&p, tekst, Autor::Claude)? {
            Odeslanie::Poszla => self.powiedz(id, format!("Odpowiedź zapisana i wychodzi do: {}.", o.imie)),
            Odeslanie::CzekaNaCzlowieka => self.powiedz(
                id,
                format!("Odpowiedź dla: {} czeka na właściciela, bo poszło już {DOSC_LISTOW} listów bez udziału człowieka. Nie wysyłaj jej drugi raz.", o.imie),
            ),
        }
        Ok(())
    }

    // ------------------------------------------------------------ pliki i stan

    fn wyslij_plik(&mut self, id: u64, sesja: String, komu: &str, plik: PathBuf, poza: bool) -> Result<()> {
        let o = match self.znajdz_osobe(komu)? {
            Ok(o) => o,
            Err(t) => {
                self.odmow(id, t);
                return Ok(());
            }
        };
        let nazwa = crate::pamiec::nazwa_folderu(&plik);
        let powod = self.czemu_pytac(&sesja, "", true, poza)?;
        let sciezka = plik.display().to_string();
        let nr = self.nowa_paczka(o.id, vec![plik], None, Some(sesja))?;
        let n = teksty::numer(&nr);
        if let Some(pod) = powod {
            let t = TrescSprawy { tekst: sciezka, pod: Some(pod.to_owned()), ..Default::default() };
            let s = self.nowa_sprawa(TypSprawy::Wyslac, o.id, nr, t)?;
            self.zrob(Skutek::Sprawa(s));
            self.powiedz(id, format!("„{nazwa}” (numer {n}) czeka na kliknięcie właściciela w oknie Przesmyku. Nie wysyłaj drugi raz."));
        } else {
            self.powiedz(id, format!("„{nazwa}” (numer {n}) jest w kolejce do: {}. Postęp pokaże przesmyk_stan.", o.imie));
        }
        Ok(())
    }

    fn stan_narzedzia(&mut self, id: u64, sesja: &str) -> Result<()> {
        let mut t = String::new();
        for p in self.w.otwarte_rozmowy(sesja)? {
            let o = self.osoba(p.osoba)?;
            writeln!(t, "- pytanie {} ({}): {}", teksty::numer(&p.nr), o.imie, self.gdzie_jest(&p)?)?;
        }
        let mut cudzych = 0;
        for p in self.w.otwarte_paczki()? {
            if p.sesja.as_deref() != Some(sesja) {
                cudzych += 1;
                continue;
            }
            let o = self.osoba(p.osoba)?;
            let stan = crate::okno::stan_paczki(self.w, self.pam, &p, &o, self.pauza()?)?;
            let zrobione = self.pam.paczki.get(&p.co.nr).map_or(0, |w| w.zrobione);
            let ile = if p.co.bajty > 0 && zrobione > 0 { format!(", {}%", (zrobione.min(p.co.bajty) as u128 * 100 / p.co.bajty as u128)) } else { String::new() };
            writeln!(t, "- plik {} „{}” ({}): {}{ile}", teksty::numer(&p.co.nr), p.co.nazwa, o.imie, crate::okno::opis_drogi(stan))?;
        }
        if t.is_empty() {
            t.push_str("Ta rozmowa nie ma niczego w drodze.\n");
        }
        if cudzych > 0 {
            writeln!(t, "Poza tą rozmową w drodze: {}.", teksty::plikow(cudzych))?;
        }
        let skonczone = self.w.skonczone_paczki(sesja)?;
        for (i, p) in skonczone.iter().take(OSTATNICH).enumerate() {
            if i == 0 {
                t.push_str("Skończone pliki, od najnowszego:\n");
            }
            let co = match p.stan {
                StanPaczki::Gotowa => "dotarł cały",
                StanPaczki::Odrzucona => "nie został przyjęty",
                StanPaczki::Wygasla => "nie dotarł przez 7 dni",
                _ => "nie został wysłany",
            };
            writeln!(t, "- plik {} „{}” ({}): {co}", teksty::numer(&p.co.nr), p.co.nazwa, self.osoba(p.osoba)?.imie)?;
        }
        if skonczone.len() > OSTATNICH {
            writeln!(t, "Starszych już nie wymieniam: {}.", skonczone.len() - OSTATNICH)?;
        }
        self.powiedz(id, t.trim_end().to_owned());
        Ok(())
    }
}

fn zly_tekst(t: &str) -> Option<String> {
    if t.trim().is_empty() {
        return Some("Tekst jest pusty.".into());
    }
    (t.len() > MAX_TEKST).then(|| {
        format!(
            "Ten tekst ma {}, a jeden list najwyżej 256 KB. Niczego nie wysłano ani nie ucięto. Zapisz go do pliku i wyślij jako plik.",
            teksty::rozmiar(t.len() as u64)
        )
    })
}

/// List o tym numerze, pełnym albo skróconym do pierwszych znaków.
fn znajdz<'a>(listy: &'a [Pytanie], numer: &str) -> Option<&'a Pytanie> {
    let n = numer.trim().trim_start_matches('#').to_ascii_lowercase();
    if n.len() < 6 {
        return None;
    }
    listy.iter().rev().find(|p| p.nr.to_string().starts_with(&n))
}
