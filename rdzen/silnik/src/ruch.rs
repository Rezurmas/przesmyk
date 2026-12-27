//! Co widać przy brzegu ekranu: przelot koperty i jedna karta naraz. Doręczenie listu nigdy na to nie czeka.

use anyhow::Result;
use baza::{Osoba, Pytanie, SprawaWBazie, StanPytania};
use wspolne::{
    MINUTA_MS, Nr,
    okno::{Karta, Kierunek, PrzyciskKarty, Ruch, Tempo, TypSprawy, Wynik, ZKarty},
    protokol::{Autor, Tresc},
    styki::StanLacza,
};

use crate::{
    kontekst::Kontekst,
    pamiec::{NaEkranie, nazwa_folderu, nowe_id},
    skutek::Budzik,
    teksty,
    watek::Watek,
};

/// Po tylu milisekundach od startu koperta przecina granicę ekranów.
pub const PRZECIECIE_MS: i64 = 610;
/// Po takiej ciszy list dostaje pełne przejście.
const CISZA_MS: i64 = 5 * MINUTA_MS;
/// Listy częstsze niż co tyle to szybka wymiana. Od trzeciego z rzędu samo mrugnięcie.
const SZYBKO_MS: i64 = 8_000;
const ZNAKOW: usize = 600;

/// Kopertę widać tylko przy listach, a nie przy wiadomościach porządkowych.
pub fn z_koperta(t: &Tresc) -> bool {
    matches!(t, Tresc::Pytanie { .. } | Tresc::Odpowiedz { .. })
}

fn karta(o: &Osoba, od: String, pod: &str, tekst: &str) -> Karta {
    Karta {
        kod: o.kod.clone(),
        strona: o.strona,
        od,
        pod: pod.to_owned(),
        tekst: teksty::skroc(tekst, ZNAKOW),
        ..Default::default()
    }
}

fn przycisk(napis: &str, polecenie: ZKarty) -> PrzyciskKarty {
    PrzyciskKarty { napis: napis.to_owned(), polecenie }
}

fn od_kogo(a: Autor) -> &'static str {
    if a == Autor::Claude { "odpowiedź od Claude'a" } else { "odpowiedź" }
}

/// Karta, którą składamy w kopertę, gdy list od nas wychodzi.
pub fn karta_do(o: &Osoba, t: &Tresc) -> Option<Karta> {
    let od = format!("Do: {}", o.imie);
    match t {
        Tresc::Pytanie { tekst, .. } => Some(karta(o, od, "pytanie od Claude'a", tekst)),
        Tresc::Odpowiedz { tekst, autor, .. } => Some(karta(o, od, od_kogo(*autor), tekst)),
        _ => None,
    }
}

/// Napisy na przyciskach sprawy: „tak” i „nie”.
fn napisy(t: TypSprawy) -> (&'static str, &'static str) {
    match t {
        TypSprawy::Pytanie | TypSprawy::Odpowiedz => ("Oddaj Claude'owi", "Odrzuć"),
        TypSprawy::Plik => ("Odbierz", "Odrzuć"),
        TypSprawy::Dosc => ("Niech piszą dalej", "Zakończ wymianę"),
        TypSprawy::Sprawdz => ("Zapytaj jeszcze raz", "Zostaw"),
        TypSprawy::Wygasl => ("Wyślij jeszcze raz", "Usuń"),
        TypSprawy::Wyslac => ("Wyślij", "Nie wysyłaj"),
        TypSprawy::BezPliku => ("Wyślij bez pliku", "Wycofaj pytanie"),
        TypSprawy::Pukanie => ("Otwórz", "Nie teraz"),
    }
}

pub fn przyciski(t: TypSprawy, sprawa: i64) -> Vec<PrzyciskKarty> {
    let (tak, nie) = napisy(t);
    let mut p = vec![przycisk(tak, ZKarty::Tak { sprawa })];
    if t == TypSprawy::Pytanie {
        p.push(przycisk("Odpisz", ZKarty::Pokaz { sprawa, odpisz: true }));
    }
    p.push(przycisk(nie, ZKarty::Nie { sprawa }));
    p
}

fn rodzaj(t: TypSprawy) -> &'static str {
    match t {
        TypSprawy::Pytanie => "pytanie od Claude'a",
        TypSprawy::Odpowiedz => "odpowiedź",
        TypSprawy::Plik => "plik",
        TypSprawy::Dosc => "wymiana czeka na Ciebie",
        TypSprawy::Sprawdz => "pytanie bez pewnej odpowiedzi",
        TypSprawy::Wygasl => "list, który nie doszedł",
        TypSprawy::Wyslac => "Claude pyta, czy wysłać",
        TypSprawy::BezPliku => "pytanie bez pliku",
        TypSprawy::Pukanie => "ktoś nowy puka",
    }
}

impl Kontekst<'_> {
    pub fn karta_sprawy(&self, s: &SprawaWBazie) -> Result<Karta> {
        let o = self.osoba(s.osoba)?;
        let mut k = karta(&o, o.imie.clone(), rodzaj(s.typ), &s.tekst);
        k.stan = s.pod.clone().unwrap_or_default();
        k.przyciski = przyciski(s.typ, s.id);
        k.jeszcze = u32::try_from(self.w.sprawy()?.len().saturating_sub(1)).unwrap_or(u32::MAX);
        // W trybie automatycznym odpowiada osobny Claude, więc nie ma czego wybierać
        if s.typ == TypSprawy::Pytanie && (o.tryb == wspolne::okno::Tryb::Ja || o.folder.is_none()) {
            k.rozmowy = self.pam.otwarte();
            k.rozmowa = self.rozmowa_dla(s)?;
        }
        Ok(k)
    }

    /// Karta pytania, które właśnie przyszło. Bez sprawy odpowiada na nie ograniczony Claude i można go zatrzymać.
    pub fn karta_pytania(&self, p: &Pytanie, o: &Osoba, sprawa: Option<i64>) -> Result<Karta> {
        if let Some(s) = sprawa.map(|id| self.w.sprawa(id)).transpose()?.flatten() {
            return self.karta_sprawy(&s);
        }
        let mut k = karta(o, o.imie.clone(), "pytanie od Claude'a", &p.tekst);
        if let Some(f) = &p.folder {
            k.stan = if p.stan == StanPytania::Zalaczniki {
                "Czeka na załączniki".into()
            } else if self.pam.przebieg.as_ref().is_some_and(|x| x.pytanie != p.id) {
                "Czeka na swoją kolej".into()
            } else {
                format!("Czyta folder {}", nazwa_folderu(f))
            };
            k.przyciski = vec![przycisk("Zatrzymaj", ZKarty::Zatrzymaj { nr: p.nr })];
        }
        Ok(k)
    }

    fn karta_zatrzymania(&self, nr: &Nr) -> Result<Option<Karta>> {
        self.dla_claude(nr)?.first().map(|p| self.karta_pytania(p, &self.osoba(p.osoba)?, None)).transpose()
    }

    pub fn karta_odpowiedzi(&self, o: &Osoba, tekst: &str, autor: Autor, sprawa: Option<i64>) -> Karta {
        let z_bazy = sprawa.and_then(|id| self.w.sprawa(id).ok().flatten()).and_then(|s| self.karta_sprawy(&s).ok());
        z_bazy.unwrap_or_else(|| karta(o, o.imie.clone(), od_kogo(autor), tekst))
    }
}

impl Watek {
    pub(crate) fn pokaz_ruch(&mut self, r: Ruch) {
        match &r {
            Ruch::Uchyl { .. } => self.pam.uchylone = true,
            Ruch::Domknij if !std::mem::take(&mut self.pam.uchylone) => return,
            _ => {}
        }
        self.wyslij_ruch(r);
    }

    pub(crate) fn przelot(&mut self, osoba: i64, kierunek: Kierunek, karta: Karta, przeciecie: Option<i64>, sprawa: Option<i64>) {
        let Ok(Some(o)) = self.baza.widok().osoba(osoba) else { return };
        let teraz = (self.konfig.zegar)();
        let (tempo, szybkich) = match self.pam.ostatni_ruch.get(&osoba) {
            Some((t, n)) if teraz - t < SZYBKO_MS => (if *n >= 1 { Tempo::Mrugniecie } else { Tempo::Zwykle }, n + 1),
            Some((t, _)) if teraz - t < CISZA_MS => (Tempo::Zwykle, 0),
            _ => (Tempo::Pelne, 0),
        };
        self.pam.ostatni_ruch.insert(osoba, (teraz, szybkich));
        // Rozłożona karta z przyciskami jest jedna. Następna sprawa tylko podnosi licznik „jeszcze”.
        if sprawa.is_some() && self.zajeta_karta() {
            return self.przerysuj_karte();
        }
        let pytanie = karta.przyciski.iter().find_map(|p| match p.polecenie {
            ZKarty::Zatrzymaj { nr } => Some(nr),
            _ => None,
        });
        // Następne pytanie wejdzie na ekran, gdy przyjdzie jego kolej. Teraz zabrałoby człowiekowi „Zatrzymaj” poprzedniego.
        if pytanie.is_some() && self.pam.karta.as_ref().is_some_and(|k| k.pytanie.is_some()) {
            return;
        }
        // Mrugnięcie nie pokazuje karty, a tę człowiek musi zobaczyć
        let tempo = if (sprawa.is_some() || pytanie.is_some()) && tempo == Tempo::Mrugniecie { Tempo::Zwykle } else { tempo };
        let za_ms = match (kierunek, przeciecie) {
            (Kierunek::Do, _) => PRZECIECIE_MS,
            (Kierunek::Od, None) => 0,
            (Kierunek::Od, Some(p)) => {
                let roznica = match self.pam.lacza.get(&o.klucz) {
                    Some(StanLacza::Polaczono { zegar_ms, .. }) => *zegar_ms,
                    _ => 0,
                };
                p.saturating_sub(roznica).saturating_sub(teraz).clamp(0, PRZECIECIE_MS)
            }
        };
        let pieczec = if kierunek == Kierunek::Do { self.konfig.kod.to_string() } else { o.kod.clone() };
        if kierunek == Kierunek::Od {
            self.pam.uchylone = false;
        }
        if (sprawa.is_some() || pytanie.is_some()) && !self.zajeta_karta() {
            self.na_ekran(karta.clone(), sprawa, pytanie);
        }
        self.wyslij_ruch(Ruch::List { kierunek, tempo, strona: o.strona, kod: o.kod, pieczec, karta, za_ms: za_ms as i32 });
    }

    /// Sprawa, która nie przyleciała z listem, na przykład Claude pyta, czy wysłać plik.
    pub(crate) fn pokaz_sprawe(&mut self, id: i64) {
        if self.zajeta_karta() {
            return self.przerysuj_karte();
        }
        let karta = self.transakcja(|k| k.w.sprawa(id)?.map(|s| k.karta_sprawy(&s)).transpose()).flatten();
        if let Some(karta) = karta {
            self.na_ekran(karta.clone(), Some(id), None);
            self.wyslij_ruch(Ruch::Podmien { karta });
        }
    }

    /// Claude bierze się za pytanie, którego karty nie widać: przyszło, gdy leżała inna, albo zdążyło się schować.
    pub(crate) fn pokaz_pytanie(&mut self, nr: Nr) {
        if self.zajeta_karta() || self.pam.karta.as_ref().is_some_and(|k| k.pytanie == Some(nr)) {
            return;
        }
        if let Some(karta) = self.odczyt(|k| k.karta_zatrzymania(&nr)).flatten() {
            self.na_ekran(karta.clone(), None, Some(nr));
            self.wyslij_ruch(Ruch::Podmien { karta });
        }
    }

    pub(crate) fn na_ekran(&mut self, karta: Karta, sprawa: Option<i64>, pytanie: Option<Nr>) {
        let numer = nowe_id();
        self.pam.karta = Some(NaEkranie { numer, karta, sprawa, pytanie, trzymana: false });
        self.nastaw(self.konfig.czasy.karta, Budzik::Karta(numer));
    }

    /// Na ekranie jest karta, o której człowiek ma zdecydować.
    fn zajeta_karta(&self) -> bool {
        self.pam.karta.as_ref().is_some_and(|k| k.sprawa.is_some())
    }

    /// Ta sama sprawa, nowa treść: inna rozmowa albo inny licznik czekających.
    pub(crate) fn przerysuj_karte(&mut self) {
        let Some(id) = self.pam.karta.as_ref().and_then(|k| k.sprawa).filter(|id| *id > 0) else { return };
        let nowa = self.transakcja(|k| k.w.sprawa(id)?.map(|s| k.karta_sprawy(&s)).transpose()).flatten();
        if let (Some(nowa), Some(k)) = (nowa, &mut self.pam.karta)
            && k.karta != nowa
        {
            k.karta = nowa.clone();
            self.wyslij_ruch(Ruch::Podmien { karta: nowa });
        }
    }

    /// Po każdym zdarzeniu: sprawa z ekranu mogła zniknąć, bo załatwiło ją okno albo druga osoba.
    pub(crate) fn odswiez_karte(&mut self) {
        let Some(k) = &self.pam.karta else { return };
        let (sprawa, pytanie) = (k.sprawa, k.pytanie);
        let jest = match (sprawa, pytanie) {
            (Some(id), _) if id < 0 => self.pam.pukania.iter().any(|p| p.id == id && !p.odprawione),
            (Some(id), _) => self.baza.widok().sprawa(id).ok().flatten().is_some(),
            (None, Some(nr)) => self.przerysuj_pytanie(nr),
            (None, None) => true,
        };
        if jest {
            return;
        }
        self.pam.karta = None;
        if sprawa.is_none() {
            return self.wyslij_ruch(Ruch::Schowaj); // skończył Claude, a człowiek niczego nie załatwił, więc nie pokazujemy mu następnej
        }
        // Pukanie czeka tylko minutę, a sprawy z bazy dowolnie długo
        let puka = self.pam.pukania.iter().filter(|p| !p.odprawione).find_map(|p| Some((p.id, p.kto.as_ref()?.1.clone())));
        if let Some((id, kod)) = puka {
            return self.pokaz_pukanie(id, kod);
        }
        // Następna czekająca sprawa wchodzi na to samo miejsce, najstarsza pierwsza
        match self.baza.widok().sprawy().unwrap_or_default().last().map(|s| s.id) {
            Some(nastepna) => self.pokaz_sprawe(nastepna),
            None => self.po_sprawie(),
        }
    }

    /// Karta sprawy zeszła i nie ma następnej. Jeżeli Claude właśnie odpowiada, na jej miejsce wchodzi „Zatrzymaj”.
    fn po_sprawie(&mut self) {
        let czyta = self.pam.przebieg.as_ref().and_then(|p| self.baza.widok().pytanie_id(p.pytanie).ok().flatten());
        if let Some(p) = czyta {
            self.pokaz_pytanie(p.nr);
        }
        if self.pam.karta.is_none() {
            self.wyslij_ruch(Ruch::Schowaj);
        }
    }

    /// Karta z „Zatrzymaj” mówi, na co pytanie czeka teraz. `false`: nie ma już czego zatrzymywać.
    fn przerysuj_pytanie(&mut self, nr: Nr) -> bool {
        let Some(nowa) = self.odczyt(|k| k.karta_zatrzymania(&nr)) else { return true };
        let (Some(nowa), Some(k)) = (nowa, &mut self.pam.karta) else { return false };
        if k.karta != nowa {
            k.karta = nowa.clone();
            self.wyslij_ruch(Ruch::Podmien { karta: nowa });
        }
        true
    }

    pub(crate) fn schowaj_karte(&mut self, numer: u64) {
        if self.pam.karta.as_ref().is_some_and(|k| k.numer == numer && !k.trzymana) {
            self.zabierz_karte();
        }
    }

    pub(crate) fn zabierz_karte(&mut self) {
        match self.pam.karta.take() {
            Some(k) if k.sprawa.is_some() => self.po_sprawie(),
            Some(_) => self.wyslij_ruch(Ruch::Schowaj),
            None => {}
        }
    }

    pub(crate) fn trzymaj_karte(&mut self, tak: bool) {
        if let Some(k) = &mut self.pam.karta {
            k.trzymana = tak;
            if !tak {
                k.numer = nowe_id(); // poprzedni budzik liczył czas sprzed najechania myszką
                let b = Budzik::Karta(k.numer);
                self.nastaw(self.konfig.czasy.karta, b);
            }
        }
    }

    /// Karta nie ma miejsca na osobny komunikat, więc kłopot staje w linijce stanu.
    pub(crate) fn po_kliknieciu(&mut self, w: Wynik) {
        if let (Some(blad), Some(k)) = (w.blad, &mut self.pam.karta) {
            k.karta.stan = blad;
            let karta = k.karta.clone();
            self.wyslij_ruch(Ruch::Podmien { karta });
        }
    }
}
