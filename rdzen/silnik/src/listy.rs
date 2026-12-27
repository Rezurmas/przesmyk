//! Listy, które przychodzą z sieci, i potwierdzenia tych, które wysłaliśmy.

use anyhow::Result;
use baza::{Osoba, Pytanie, StanPaczki, StanPytania, WynikPytania};
use bytes::Bytes;
use tokio::sync::oneshot;
use wspolne::{
    Klucz, Nr,
    okno::{Kierunek, Ruch, Tryb, nazwa_pliku},
    protokol::{List, MAX_WYCOFANYCH, Odbior, Odmowa, Tresc, UOdbiorcy, Zalacznik},
};

use crate::{kontekst::Kontekst, skutek::Skutek};

/// Granice skrzynki od jednej osoby. Dalej jej program słyszy „skrzynka pełna” i czeka, nic nie ginie.
const MAX_LISTOW: u64 = 500;
const MAX_BAJTOW: u64 = 50 * 1024 * 1024;
const MAX_PACZEK: usize = 200;

impl Kontekst<'_> {
    pub fn list_z_sieci(&mut self, od: Klucz, tresc: &[u8], odp: oneshot::Sender<Option<Bytes>>) -> Result<()> {
        // Obcy, usunięty i wstrzymany nie dostają żadnej odpowiedzi, tak jakby tego komputera nie było
        let Some(o) = self.w.osoba_klucza(&od)? else { return Ok(()) };
        if o.stop || self.pauza()? {
            return Ok(());
        }
        let l = match List::odkoduj(tresc) {
            Ok(l) => l,
            Err(e) => {
                tracing::warn!(od = od.krotko(), blad = %e, "list odrzucony");
                self.zrob(Skutek::Potwierdz(odp, Odbior::ZlyList));
                return Ok(());
            }
        };
        if self.w.zna_numer(&od, &l.nr)? {
            self.zrob(Skutek::Potwierdz(odp, Odbior::Zapisany));
            return Ok(());
        }
        if self.pelna_skrzynka(&o, &l.tresc)? {
            self.zrob(Skutek::Potwierdz(odp, Odbior::SkrzynkaPelna));
            return Ok(());
        }
        self.w.nowy_numer(&od, &l.nr)?;
        self.zrob(Skutek::Potwierdz(odp, Odbior::Zapisany));
        match l.tresc {
            Tresc::Pytanie { tekst, zalaczniki, czlowiek } => {
                self.przyszlo_pytanie(&o, l.nr, l.kolejny, tekst, zalaczniki, czlowiek, l.przeciecie)
            }
            Tresc::Odpowiedz { na, tekst, autor, czlowiek } => self.przyszla_odpowiedz(&o, &na, tekst, autor, czlowiek, l.przeciecie),
            Tresc::Odmowa { na, powod } => self.przyszla_odmowa(&o, &na, powod),
            Tresc::Postep { na, stan } => self.przyszedl_postep(&o, &na, stan),
            Tresc::Wycofane { ktore, wygasly } => self.przyszlo_wycofanie(&o, &ktore, wygasly),
            Tresc::Paczka(p) => self.przyszla_paczka(&o, p),
            Tresc::DecyzjaPaczki { paczka, decyzja } => self.przyszla_decyzja(&o, &paczka, l.kolejny, decyzja),
            Tresc::PaczkaCala { paczka } => self.paczka_doszla(&o, &paczka),
            Tresc::Nieznana => Ok(()),
        }
    }

    fn pelna_skrzynka(&self, o: &Osoba, t: &Tresc) -> Result<bool> {
        Ok(match t {
            Tresc::Pytanie { tekst, .. } | Tresc::Odpowiedz { tekst, .. } => {
                let (ile, bajty) = self.w.skrzynka(o.id)?;
                ile >= MAX_LISTOW || bajty + tekst.len() as u64 > MAX_BAJTOW
            }
            Tresc::Paczka(_) => {
                self.w.otwarte_paczki()?.iter().filter(|p| p.osoba == o.id && p.kierunek == Kierunek::Od).count() >= MAX_PACZEK
                    || self.za_duzo_decyzji(o.id, MAX_PACZEK)?
            }
            _ => false,
        })
    }

    #[allow(clippy::too_many_arguments)]
    fn przyszlo_pytanie(
        &mut self,
        o: &Osoba,
        nr: Nr,
        kolejny: u64,
        tekst: String,
        mut zalaczniki: Vec<Zalacznik>,
        czlowiek: bool,
        przeciecie: Option<i64>,
    ) -> Result<()> {
        // Cudze pytanie nie może przejąć numeru naszej sprawy u tej samej osoby.
        if self.w.pytanie(Kierunek::Do, o.id, &nr)?.is_some() {
            return Ok(());
        }
        // Tak samo jak przy odpowiedzi: cudze słowo o człowieku nie zeruje licznika
        if !czlowiek {
            self.w.policz_list(o.id, false, None)?;
        }
        for z in &mut zalaczniki {
            z.nazwa = nazwa_pliku(&z.nazwa);
        }
        let sam = o.tryb == Tryb::Sam && o.folder.is_some();
        let mut p = Pytanie {
            id: 0,
            nr,
            osoba: o.id,
            kierunek: Kierunek::Od,
            kolejny,
            // Zegar drugiej osoby może się mylić, dlatego liczy się nasz
            kiedy: self.teraz,
            tekst,
            zalaczniki,
            stan: if sam { StanPytania::Kolejka } else { StanPytania::Czlowiek },
            sesja: None,
            folder: o.folder.clone().filter(|_| sam),
            zgoda: o.zgoda,
            wynik: None,
            odpowiedz: None,
            postep: None,
            zmiana: self.teraz,
        };
        let gotowe = self.zalaczniki_gotowe(&p)?;
        if !gotowe {
            p.stan = StanPytania::Zalaczniki;
        }
        p.id = self.w.dodaj_pytanie(&p)?;
        let sprawa = if sam { None } else { Some(self.sprawa_pytania(&p, None)?) };
        let karta = self.karta_pytania(&p, o, sprawa)?;
        self.zrob(Skutek::Przelot { osoba: o.id, kierunek: Kierunek::Od, karta, przeciecie, sprawa });
        match (gotowe, sam) {
            (false, _) => self.postep(&p, UOdbiorcy::CzekaNaZalaczniki)?,
            (true, false) => self.postep(&p, UOdbiorcy::CzekaNaZgode)?,
            (true, true) => self.zrob(Skutek::Automat),
        }
        Ok(())
    }

    /// Wszystkie pliki pytania są na dysku albo nadawca z nich zrezygnował.
    pub fn zalaczniki_gotowe(&self, p: &Pytanie) -> Result<bool> {
        let klucz = self.osoba(p.osoba)?.klucz;
        for z in &p.zalaczniki {
            let zalatwiony = match self.w.paczka(&z.paczka)? {
                Some(x) => x.osoba == p.osoba && x.kierunek == p.kierunek && matches!(x.stan, StanPaczki::Gotowa | StanPaczki::Wycofana),
                // Znamy numer, a paczki nie ma: nadawca wycofał ją, zanim zdążyła przyjść
                None => self.w.zna_numer(&klucz, &z.paczka)?,
            };
            if !zalatwiony {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// Coś się zmieniło w załącznikach. Gdy to był ostatni brakujący, pytanie rusza dalej.
    pub fn sprawdz_zalaczniki(&mut self, osoba: i64, nr: &Nr) -> Result<()> {
        let Some(p) = self.w.pytanie(Kierunek::Od, osoba, nr)?.filter(|p| p.stan == StanPytania::Zalaczniki) else { return Ok(()) };
        if !self.zalaczniki_gotowe(&p)? {
            return Ok(());
        }
        if p.folder.is_some() {
            self.w.stan_bez_spraw(p.id, StanPytania::Kolejka, self.teraz)?;
            self.zrob(Skutek::Automat);
        } else {
            self.w.stan_bez_spraw(p.id, StanPytania::Czlowiek, self.teraz)?;
            self.postep(&p, UOdbiorcy::CzekaNaZgode)?;
        }
        Ok(())
    }

    fn przyszla_odmowa(&mut self, o: &Osoba, na: &Nr, powod: Odmowa) -> Result<()> {
        let Some(p) = self.nasze_otwarte(o.id, na)? else { return Ok(()) };
        let wynik = match powod {
            Odmowa::Odrzucone | Odmowa::Inna => WynikPytania::Odrzucone,
            Odmowa::Zakonczona => WynikPytania::Zakonczone,
            Odmowa::Przerwane => WynikPytania::Przerwane,
        };
        self.w.usun_wychodzacy(na)?;
        self.zakoncz_nasze(&p, wynik, None)
    }

    fn przyszedl_postep(&mut self, o: &Osoba, na: &Nr, stan: UOdbiorcy) -> Result<()> {
        let Some(p) = self.nasze_otwarte(o.id, na)? else { return Ok(()) };
        self.w.postep_pytania(p.id, stan)?;
        if stan == UOdbiorcy::CzytaClaude {
            self.zrob(Skutek::Ruch(Ruch::Uchyl { strona: o.strona, kod: o.kod.clone() }));
        }
        Ok(())
    }

    /// Tych listów już nie będzie. Numery zapamiętujemy, więc spóźniona kopia nie wejdzie jako nowa.
    fn przyszlo_wycofanie(&mut self, o: &Osoba, ktore: &[Nr], wygasly: bool) -> Result<()> {
        for nr in ktore {
            if self.w.nowy_numer(&o.klucz, nr)? {
                continue; // nic pod tym numerem nie przyszło, a lista bywa długa
            }
            if let Some(p) = self.w.pytanie(Kierunek::Od, o.id, nr)?.filter(|p| p.stan != StanPytania::Koniec) {
                let wynik = if wygasly { WynikPytania::Wygaslo } else { WynikPytania::Wycofane };
                self.zapomnij_cudze(&p, wynik)?;
            }
            if let Some(x) = self.w.paczka(nr)?.filter(|x| x.osoba == o.id && x.kierunek == Kierunek::Od && x.stan != StanPaczki::Gotowa) {
                self.w.stan_paczki(nr, StanPaczki::Wycofana)?;
                self.zrob(Skutek::PorzucPaczke(x.co.nr));
            }
        }
        for p in self.w.pytania_w_stanie(Kierunek::Od, &[StanPytania::Zalaczniki])?.iter().filter(|p| p.osoba == o.id) {
            self.sprawdz_zalaczniki(o.id, &p.nr)?;
        }
        self.rusz_kolejke(o)
    }

    /// Druga strona potwierdziła list. Spóźnione potwierdzenie listu, który już wycofaliśmy, niczego nie zmienia.
    pub fn dostarczony(&mut self, osoba: i64, nr: Nr, zapisany: bool) -> Result<()> {
        let Some(l) = self.w.wychodzacy(&nr)?.filter(|l| l.osoba == osoba) else { return Ok(()) };
        self.w.usun_wychodzacy(&nr)?;
        match l.tresc {
            Tresc::Pytanie { .. } => {
                // Odpowiedź potrafi wyprzedzić potwierdzenie pytania
                if let Some(p) = self.w.pytanie(Kierunek::Do, osoba, &nr)?.filter(|p| p.stan == StanPytania::Wychodzi) {
                    if zapisany {
                        self.w.stan_bez_spraw(p.id, StanPytania::Dotarlo, self.teraz)?;
                    } else {
                        self.zakoncz_nasze(&p, WynikPytania::Nieprzyjete, None)?;
                    }
                }
            }
            Tresc::Paczka(p) if !zapisany => self.paczka_przepadla(&p.nr, StanPaczki::Odrzucona, "Program drugiej osoby nie umie tego przyjąć.")?,
            _ => {}
        }
        Ok(())
    }

    /// Listy, które przez tydzień nie wyszły. Nadawca widzi to i może wysłać je jeszcze raz.
    pub fn wygas(&mut self) -> Result<()> {
        let mut ogloszenia: Vec<(i64, Vec<Nr>)> = vec![];
        for l in self.w.wygasle(self.teraz)? {
            self.w.usun_wychodzacy(&l.nr)?;
            let wazny = match &l.tresc {
                Tresc::Pytanie { .. } => {
                    if let Some(p) = self.w.pytanie(Kierunek::Do, l.osoba, &l.nr)?.filter(|p| p.stan == StanPytania::Wychodzi) {
                        self.zakoncz_nasze(&p, WynikPytania::Wygaslo, None)?;
                        self.sprawa_wygaslego(&l)?;
                    }
                    true
                }
                Tresc::Odpowiedz { .. } => {
                    self.sprawa_wygaslego(&l)?;
                    true
                }
                Tresc::Paczka(p) => {
                    // Załącznik wygasa razem ze swoim pytaniem i razem z nim wyjdzie jeszcze raz
                    if self.w.paczka(&p.nr)?.is_some_and(|x| x.stan.otwarta()) {
                        self.w.stan_paczki(&p.nr, StanPaczki::Wygasla)?;
                        self.zrob(Skutek::PorzucPaczke(p.nr));
                        if p.do_pytania.is_none() {
                            self.sprawa_wygaslego(&l)?;
                        }
                    }
                    true
                }
                _ => false,
            };
            if wazny {
                match ogloszenia.iter_mut().find(|(o, _)| *o == l.osoba) {
                    Some((_, n)) => n.push(l.nr),
                    None => ogloszenia.push((l.osoba, vec![l.nr])),
                }
            }
        }
        for (osoba, ktore) in ogloszenia {
            for czesc in ktore.chunks(MAX_WYCOFANYCH) {
                self.wyslij(osoba, Nr::losowy(), &Tresc::Wycofane { ktore: czesc.to_vec(), wygasly: true })?;
            }
        }
        Ok(())
    }
}
