use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use wspolne::{Nr, okno::TypSprawy};

use crate::{Widok, na_slowo, ze_slowa};

#[derive(Clone, Debug, PartialEq)]
pub struct SprawaWBazie {
    pub id: i64,
    pub typ: TypSprawy,
    pub osoba: i64,
    pub nr: Nr,
    pub kiedy: i64,
    pub tekst: String,
    pub pod: Option<String>,
    /// Przy pytaniu: rozmowa wskazana przez człowieka zamiast domyślnej.
    pub rozmowa: Option<String>,
    /// Wstrzymany list, gotowy do wysłania.
    pub dane: Option<String>,
}

const POLA: &str = "id, typ, osoba, nr, kiedy, tekst, pod, rozmowa, dane";

fn z_wiersza(r: &Row) -> rusqlite::Result<SprawaWBazie> {
    Ok(SprawaWBazie {
        id: r.get("id")?,
        typ: ze_slowa(r, "typ")?,
        osoba: r.get("osoba")?,
        nr: Nr(r.get("nr")?),
        kiedy: r.get("kiedy")?,
        tekst: r.get("tekst")?,
        pod: r.get("pod")?,
        rozmowa: r.get("rozmowa")?,
        dane: r.get("dane")?,
    })
}

impl Widok<'_> {
    /// Ta sama sprawa drugi raz tylko odświeża treść i zachowuje numer. Pole `id` nadaje baza.
    pub fn dodaj_sprawe(&self, s: &SprawaWBazie) -> Result<i64> {
        Ok(self
            .prepare_cached(
                "INSERT INTO sprawy (typ, osoba, nr, kiedy, tekst, pod, rozmowa, dane) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                 ON CONFLICT (typ, osoba, nr) DO UPDATE SET tekst = excluded.tekst, pod = excluded.pod, dane = excluded.dane
                 RETURNING id",
            )?
            .query_row(params![na_slowo(&s.typ), s.osoba, s.nr.0, s.kiedy, s.tekst, s.pod, s.rozmowa, s.dane], |r| r.get(0))?)
    }

    pub fn sprawy(&self) -> Result<Vec<SprawaWBazie>> {
        let mut z = self.prepare_cached(&format!("SELECT {POLA} FROM sprawy ORDER BY id DESC"))?;
        Ok(z.query_map([], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn sprawa(&self, id: i64) -> Result<Option<SprawaWBazie>> {
        Ok(self.prepare_cached(&format!("SELECT {POLA} FROM sprawy WHERE id = ?1"))?.query_row([id], z_wiersza).optional()?)
    }

    pub fn sprawa_o(&self, typ: TypSprawy, osoba: i64, nr: &Nr) -> Result<Option<SprawaWBazie>> {
        Ok(self
            .prepare_cached(&format!("SELECT {POLA} FROM sprawy WHERE typ = ?1 AND osoba = ?2 AND nr = ?3"))?
            .query_row(params![na_slowo(&typ), osoba, nr.0], z_wiersza)
            .optional()?)
    }

    pub fn usun_sprawe(&self, id: i64) -> Result<bool> {
        Ok(self.execute("DELETE FROM sprawy WHERE id = ?1", [id])? == 1)
    }

    pub fn rozmowa_sprawy(&self, id: i64, rozmowa: &str) -> Result<()> {
        self.execute("UPDATE sprawy SET rozmowa = ?2 WHERE id = ?1", params![id, rozmowa])?;
        Ok(())
    }
}
