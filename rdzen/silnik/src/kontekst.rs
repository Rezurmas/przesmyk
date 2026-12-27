//! Wszystko, czego potrzebuje obsługa jednego zdarzenia: otwarta transakcja, pamięć do odczytu i lista skutków.

use anyhow::{Context as _, Result};
use baza::{Osoba, Pytanie, SprawaWBazie, Widok};
use wspolne::{
    Nr,
    okno::{Dokad, Limity, TypSprawy},
    protokol::{Tresc, UOdbiorcy},
    styki::Klod,
};

use crate::{KonfigSilnika, pamiec::Pamiec, skutek::Skutek};

pub struct Kontekst<'a> {
    pub w: &'a Widok<'a>,
    pub pam: &'a Pamiec,
    pub k: &'a KonfigSilnika,
    pub klod: &'a dyn Klod,
    pub teraz: i64,
    pub skutki: Vec<Skutek>,
}

/// Treść nowej sprawy. Osoba, numer i czas są zawsze te same co w liście, którego dotyczy.
#[derive(Default)]
pub struct TrescSprawy {
    pub tekst: String,
    pub pod: Option<String>,
    pub dane: Option<String>,
}

impl Kontekst<'_> {
    pub fn zrob(&mut self, s: Skutek) {
        self.skutki.push(s);
    }

    pub fn osoba(&self, id: i64) -> Result<Osoba> {
        self.w.osoba(id)?.context("nie ma już takiej osoby")
    }

    pub fn pauza(&self) -> Result<bool> {
        Ok(self.w.ustawienie("pauza")?.unwrap_or(false))
    }
    pub fn dokad(&self) -> Result<Dokad> {
        Ok(self.w.ustawienie("dokad")?.unwrap_or_default())
    }
    pub fn limity(&self) -> Result<Limity> {
        Ok(self.w.ustawienie("limity")?.unwrap_or_default())
    }

    /// Wkłada list do kolejki i zwraca jego kolejny numer. Wyjdzie po zapisie, a gdy osoby nie ma, poczeka.
    pub fn wyslij(&mut self, osoba: i64, nr: Nr, tresc: &Tresc) -> Result<u64> {
        // Krótkie wiadomości porządkowe czekają dłużej, bo bez nich druga strona trzymałaby coś w nieskończoność
        let zycie = match tresc {
            Tresc::Pytanie { .. } | Tresc::Odpowiedz { .. } | Tresc::Paczka(_) => self.k.czasy.zycie_listu_ms,
            _ => 4 * self.k.czasy.zycie_listu_ms,
        };
        let l = self.w.wyslij(osoba, nr, tresc, self.teraz, self.teraz.saturating_add(zycie))?;
        self.zrob(Skutek::Rusz(osoba));
        Ok(l.kolejny)
    }

    /// Mówi nadawcy pytania, co się z nim dzieje. Czeka tylko ostatnia wieść, a z końcem pytania znika i ona:
    /// odpowiedź i odmowa mówią same za siebie, a po wycofaniu nikt już na nią nie czeka.
    pub fn postep(&mut self, p: &Pytanie, stan: UOdbiorcy) -> Result<()> {
        self.w.usun_postep(p.osoba, &p.nr)?;
        self.wyslij(p.osoba, Nr::losowy(), &Tresc::Postep { na: p.nr, stan })?;
        Ok(())
    }

    /// Od naszego ostatniego listu do tej osoby odezwał się człowiek: kliknięciem w jej sprawie albo pisząc w tej rozmowie.
    pub fn czlowiek(&self, o: &Osoba, sesja: Option<&str>) -> bool {
        let w_rozmowie = sesja.and_then(|s| self.pam.rozmowy.get(s)).map(|z| z.czlowiek);
        // Czas z przyszłości zostaje po źle ustawionym zegarze i nic już nie mówi
        let w_rozmowie = w_rozmowie.filter(|t| *t <= self.teraz).unwrap_or(0);
        w_rozmowie.max(o.klik) > o.ostatni_moj
    }

    /// Człowiek zdecydował o czymś w sprawie tej osoby. Liczy się także wtedy, gdy nasz ostatni list wyszedł w tej samej milisekundzie.
    pub fn kliknal(&mut self, o: &Osoba) -> Result<()> {
        self.w.klik(o.id, self.teraz.max(o.ostatni_moj + 1))
    }

    pub fn nowa_sprawa(&mut self, typ: TypSprawy, osoba: i64, nr: Nr, t: TrescSprawy) -> Result<i64> {
        let TrescSprawy { tekst, pod, dane } = t;
        self.w.dodaj_sprawe(&SprawaWBazie { id: 0, typ, osoba, nr, kiedy: self.teraz, tekst, pod, rozmowa: None, dane })
    }
}
