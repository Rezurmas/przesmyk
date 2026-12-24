use std::path::PathBuf;

use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use wspolne::{
    Nr,
    okno::Kierunek,
    protokol::{UOdbiorcy, Zalacznik},
};

use crate::{Widok, na_slowo, slowa, z_json};

slowa!(StanPytania {
    // od nas
    /// Czeka na kliknięcie, zanim w ogóle wyjdzie.
    Wstrzymane = "wstrzymane",
    Wychodzi = "wychodzi",
    Dotarlo = "dotarlo",
    /// Wiadomo, jak się skończyło, ale rozmowa, która pytała, jeszcze o tym nie wie.
    Gotowe = "gotowe",

    // do nas
    /// Czeka na załączniki.
    Zalaczniki = "zalaczniki",
    /// Czeka na człowieka, jest o tym sprawa.
    Czlowiek = "czlowiek",
    /// Człowiek oddał je rozmowie, a ona jeszcze go nie przeczytała.
    Rozmowa = "rozmowa",
    /// Czeka, aż ograniczony Claude skończy poprzednie.
    Kolejka = "kolejka",
    /// Ograniczony Claude właśnie pracuje.
    Czyta = "czyta",
    /// Claude przeczytał i ma odpowiedzieć.
    Oddane = "oddane",
    /// Odpowiedź czeka na kliknięcie.
    Odpowiedz = "odpowiedz",

    // w obu kierunkach
    Koniec = "koniec",
});

slowa!(
    /// Jak skończyło się pytanie.
    WynikPytania {
        Odpowiedz = "odpowiedz",
        Odrzucone = "odrzucone",
        Zakonczone = "zakonczone",
        Przerwane = "przerwane",
        Wygaslo = "wygaslo",
        Wycofane = "wycofane",
        /// Człowiek nie pozwolił go wysłać.
        Niewyslane = "niewyslane",
        /// Program drugiej osoby nie umie go przyjąć.
        Nieprzyjete = "nieprzyjete",
    }
);

#[derive(Clone, Debug, PartialEq)]
pub struct Pytanie {
    pub id: i64,
    pub nr: Nr,
    pub osoba: i64,
    pub kierunek: Kierunek,
    pub kolejny: u64,
    pub kiedy: i64,
    pub tekst: String,
    pub zalaczniki: Vec<Zalacznik>,
    pub stan: StanPytania,
    pub sesja: Option<String>,
    pub folder: Option<PathBuf>,
    pub zgoda: i64,
    pub wynik: Option<WynikPytania>,
    pub odpowiedz: Option<String>,
    pub postep: Option<UOdbiorcy>,
    pub zmiana: i64,
}

const POLA: &str =
    "id, nr, osoba, kierunek, kolejny, kiedy, tekst, zalaczniki, stan, sesja, folder, zgoda, wynik, odpowiedz, postep, zmiana";

pub(crate) fn kierunek(k: Kierunek) -> i64 {
    (k == Kierunek::Do) as i64
}
pub(crate) fn z_kierunku(n: i64) -> Kierunek {
    if n == 0 { Kierunek::Od } else { Kierunek::Do }
}

fn z_wiersza(r: &Row) -> rusqlite::Result<Pytanie> {
    Ok(Pytanie {
        id: r.get("id")?,
        nr: Nr(r.get("nr")?),
        osoba: r.get("osoba")?,
        kierunek: z_kierunku(r.get("kierunek")?),
        kolejny: r.get::<_, i64>("kolejny")?.max(0) as u64,
        kiedy: r.get("kiedy")?,
        tekst: r.get("tekst")?,
        zalaczniki: z_json(&r.get::<_, String>("zalaczniki")?)?,
        stan: r.get("stan")?,
        sesja: r.get("sesja")?,
        folder: r.get::<_, Option<String>>("folder")?.map(PathBuf::from),
        zgoda: r.get("zgoda")?,
        wynik: r.get("wynik")?,
        odpowiedz: r.get("odpowiedz")?,
        postep: r.get::<_, Option<String>>("postep")?.and_then(|s| serde_json::from_value(s.into()).ok()),
        zmiana: r.get("zmiana")?,
    })
}

impl Widok<'_> {
    /// Pole `id` nowego pytania nadaje baza.
    pub fn dodaj_pytanie(&self, p: &Pytanie) -> Result<i64> {
        self.prepare_cached(
            "INSERT INTO pytania (nr, osoba, kierunek, kolejny, kiedy, tekst, zalaczniki, stan, sesja, folder, zgoda, zmiana)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?5)",
        )?
        .execute(params![
            p.nr.0,
            p.osoba,
            kierunek(p.kierunek),
            i64::try_from(p.kolejny).unwrap_or(i64::MAX),
            p.kiedy,
            p.tekst,
            serde_json::to_string(&p.zalaczniki)?,
            p.stan,
            p.sesja,
            p.folder.as_ref().map(|f| f.to_string_lossy()),
            p.zgoda,
        ])?;
        Ok(self.last_insert_rowid())
    }

    pub fn pytanie(&self, k: Kierunek, osoba: i64, nr: &Nr) -> Result<Option<Pytanie>> {
        Ok(self
            .prepare_cached(&format!("SELECT {POLA} FROM pytania WHERE kierunek = ?1 AND osoba = ?2 AND nr = ?3"))?
            .query_row(params![kierunek(k), osoba, nr.0], z_wiersza)
            .optional()?)
    }

    pub fn pytanie_id(&self, id: i64) -> Result<Option<Pytanie>> {
        Ok(self.prepare_cached(&format!("SELECT {POLA} FROM pytania WHERE id = ?1"))?.query_row([id], z_wiersza).optional()?)
    }

    pub fn pytania_w_stanie(&self, k: Kierunek, stany: &[StanPytania]) -> Result<Vec<Pytanie>> {
        let mut w = vec![];
        let mut z = self.prepare_cached(&format!("SELECT {POLA} FROM pytania WHERE kierunek = ?1 AND stan = ?2 ORDER BY osoba, kolejny"))?;
        for s in stany {
            for p in z.query_map(params![kierunek(k), s], z_wiersza)? {
                w.push(p?);
            }
        }
        w.sort_by_key(|p| p.id);
        Ok(w)
    }

    /// Wszystko, co dotyczy jednej rozmowy: pytania, które zadała, i te, które dostała. W kolejności nadania.
    pub fn pytania_rozmowy(&self, sesja: &str) -> Result<Vec<Pytanie>> {
        let mut z = self.prepare_cached(&format!("SELECT {POLA} FROM pytania WHERE sesja = ?1 ORDER BY osoba, kierunek, kolejny"))?;
        Ok(z.query_map([sesja], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    /// To samo bez zakończonych. Potrzebne przy każdym ruchu rozmowy, a jej historia bywa długa.
    pub fn otwarte_rozmowy(&self, sesja: &str) -> Result<Vec<Pytanie>> {
        let mut z = self.prepare_cached(&format!(
            "SELECT {POLA} FROM pytania WHERE sesja = ?1 AND stan <> 'koniec' ORDER BY osoba, kierunek, kolejny"
        ))?;
        Ok(z.query_map([sesja], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Zmienia stan i sprzątając po sobie kasuje sprawy o tym pytaniu. Nową sprawę dodaje ten, kto zmienia stan.
    pub fn stan_pytania(&self, id: i64, stan: StanPytania, teraz: i64) -> Result<()> {
        self.prepare_cached("UPDATE pytania SET stan = ?2, zmiana = ?3 WHERE id = ?1")?.execute(params![id, stan, teraz])?;
        self.prepare_cached(
            "DELETE FROM sprawy WHERE (osoba, nr) = (SELECT osoba, nr FROM pytania WHERE id = ?1)
             AND (typ <> 'odpowiedz' OR (SELECT kierunek FROM pytania WHERE id = ?1) = 1)
             AND typ IN ('pytanie', 'odpowiedz', 'dosc', 'sprawdz', 'wygasl', 'wyslac', 'bez_pliku')",
        )?
        .execute([id])?;
        Ok(())
    }

    /// Wycofany przed odczytem list zostawia numer do rozpoznania powtórek, bez treści i nazw.
    pub fn wyczysc_tresc(&self, id: i64) -> Result<()> {
        self.execute("UPDATE pytania SET tekst = '', zalaczniki = '[]' WHERE id = ?1 AND stan = 'koniec'", [id])?;
        Ok(())
    }

    /// Zmienia sam stan. Sprawy zostają: ta sama karta mówi dalej o tym samym pytaniu, na przykład gdy doszły załączniki.
    pub fn stan_bez_spraw(&self, id: i64, stan: StanPytania, teraz: i64) -> Result<()> {
        self.prepare_cached("UPDATE pytania SET stan = ?2, zmiana = ?3 WHERE id = ?1")?.execute(params![id, stan, teraz])?;
        Ok(())
    }

    /// Kolejny numer listu poznajemy dopiero przy wysyłaniu, a wstrzymane pytanie czeka na zgodę bez niego.
    pub fn kolejny_pytania(&self, id: i64, kolejny: u64) -> Result<()> {
        self.prepare_cached("UPDATE pytania SET kolejny = ?2 WHERE id = ?1")?.execute(params![id, i64::try_from(kolejny).unwrap_or(i64::MAX)])?;
        Ok(())
    }

    /// Pytanie dostaje zgodę obowiązującą teraz, bo człowiek właśnie zdecydował o nim jeszcze raz.
    pub fn zgoda_pytania(&self, id: i64, zgoda: i64, folder: Option<&std::path::Path>) -> Result<()> {
        self.execute("UPDATE pytania SET zgoda = ?2, folder = ?3 WHERE id = ?1", params![id, zgoda, folder.map(|f| f.to_string_lossy())])?;
        Ok(())
    }

    pub fn oddaj_rozmowie(&self, id: i64, sesja: Option<&str>) -> Result<()> {
        self.prepare_cached("UPDATE pytania SET sesja = ?2 WHERE id = ?1")?.execute(params![id, sesja])?;
        Ok(())
    }

    pub fn zakoncz_pytanie(&self, id: i64, stan: StanPytania, wynik: WynikPytania, odpowiedz: Option<&str>, teraz: i64) -> Result<()> {
        self.stan_pytania(id, stan, teraz)?;
        self.prepare_cached("UPDATE pytania SET wynik = ?2, odpowiedz = ?3 WHERE id = ?1")?.execute(params![id, wynik, odpowiedz])?;
        Ok(())
    }

    pub fn zalaczniki_pytania(&self, id: i64, z: &[Zalacznik]) -> Result<()> {
        self.execute("UPDATE pytania SET zalaczniki = ?2 WHERE id = ?1", params![id, serde_json::to_string(z)?])?;
        Ok(())
    }

    pub fn postep_pytania(&self, id: i64, p: UOdbiorcy) -> Result<()> {
        self.prepare_cached("UPDATE pytania SET postep = ?2 WHERE id = ?1")?.execute(params![id, na_slowo(&p)])?;
        Ok(())
    }

    /// Nieodebrane listy od tej osoby: ile ich jest i ile zajmują.
    pub fn skrzynka(&self, osoba: i64) -> Result<(u64, u64)> {
        let (ile, bajty): (i64, i64) = self
            .prepare_cached(
                "SELECT count(*), coalesce(sum(length(CAST(tekst AS BLOB)) + length(CAST(zalaczniki AS BLOB)) + coalesce(length(CAST(odpowiedz AS BLOB)), 0)), 0) FROM pytania
                 WHERE osoba = ?1 AND stan <> 'koniec' AND ((kierunek = 0 AND stan <> 'oddane') OR (kierunek = 1 AND stan = 'gotowe'))",
            )?
            .query_row([osoba], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok((ile.max(0) as u64, bajty.max(0) as u64))
    }

    /// Kasuje treść wszystkiego, co zakończone i starsze niż podana chwila. Numery listów zostają w `numery`.
    pub fn skasuj_historie(&self, starsze_niz: i64) -> Result<usize> {
        let n = self.execute("DELETE FROM pytania WHERE stan = 'koniec' AND zmiana <= ?1
             AND NOT EXISTS (SELECT 1 FROM sprawy s WHERE s.osoba = pytania.osoba AND s.nr = pytania.nr)", [starsze_niz])?;
        self.execute("DELETE FROM paczki WHERE stan IN ('gotowa', 'odrzucona', 'wycofana', 'wygasla') AND kiedy <= ?1
             AND NOT EXISTS (SELECT 1 FROM pytania p WHERE p.osoba = paczki.osoba AND p.nr = paczki.do_pytania AND p.stan <> 'koniec')
             AND NOT EXISTS (SELECT 1 FROM sprawy s WHERE s.osoba = paczki.osoba AND s.nr IN (paczki.nr, paczki.do_pytania))", [starsze_niz])?;
        Ok(n)
    }
}
