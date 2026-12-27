use anyhow::{Context, Result};
use rusqlite::{OptionalExtension, Row, params};
use wspolne::{Nr, protokol::Tresc};

use crate::{Widok, z_json};

#[derive(Clone, Debug, PartialEq)]
pub struct Wychodzacy {
    pub id: i64,
    pub osoba: i64,
    pub nr: Nr,
    pub kolejny: u64,
    pub utworzony: i64,
    pub wygasa: i64,
    pub tresc: Tresc,
}

const POLA: &str = "id, osoba, nr, kolejny, utworzony, wygasa, tresc";

fn z_wiersza(r: &Row) -> rusqlite::Result<Wychodzacy> {
    Ok(Wychodzacy {
        id: r.get("id")?,
        osoba: r.get("osoba")?,
        nr: Nr(r.get("nr")?),
        kolejny: r.get::<_, i64>("kolejny")?.max(0) as u64,
        utworzony: r.get("utworzony")?,
        wygasa: r.get("wygasa")?,
        tresc: z_json(&r.get::<_, String>("tresc")?)?,
    })
}

impl Widok<'_> {
    /// Kolejny numer nadaje się tu, w tej samej transakcji, więc nie ma dwóch listów z tym samym.
    pub fn wyslij(&self, osoba: i64, nr: Nr, tresc: &Tresc, teraz: i64, wygasa: i64) -> Result<Wychodzacy> {
        let kolejny: i64 = self
            .prepare_cached("UPDATE osoby SET nast_kolejny = nast_kolejny + 1 WHERE id = ?1 RETURNING nast_kolejny - 1")?
            .query_row([osoba], |r| r.get(0))
            .optional()?
            .context("nie ma już takiej osoby")?;
        self.prepare_cached("INSERT INTO wychodzace (osoba, nr, kolejny, utworzony, wygasa, tresc) VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?
            .execute(params![osoba, nr.0, kolejny, teraz, wygasa, serde_json::to_string(tresc)?])?;
        Ok(Wychodzacy { id: self.last_insert_rowid(), osoba, nr, kolejny: kolejny as u64, utworzony: teraz, wygasa, tresc: tresc.clone() })
    }

    pub fn wychodzace(&self, osoba: i64) -> Result<Vec<Wychodzacy>> {
        let mut z = self.prepare_cached(&format!("SELECT {POLA} FROM wychodzace WHERE osoba = ?1 ORDER BY kolejny"))?;
        Ok(z.query_map([osoba], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn wychodzacy(&self, nr: &Nr) -> Result<Option<Wychodzacy>> {
        Ok(self.prepare_cached(&format!("SELECT {POLA} FROM wychodzace WHERE nr = ?1"))?.query_row([nr.0], z_wiersza).optional()?)
    }

    /// Prawda, gdy list jeszcze czekał. Spóźnione potwierdzenie wycofanego listu niczego nie zmienia.
    pub fn usun_wychodzacy(&self, nr: &Nr) -> Result<bool> {
        Ok(self.prepare_cached("DELETE FROM wychodzace WHERE nr = ?1")?.execute([nr.0])? == 1)
    }

    /// Usuwa czekające wieści o tym, co dzieje się z pytaniem tej osoby.
    pub fn usun_postep(&self, osoba: i64, na: &Nr) -> Result<()> {
        self.prepare_cached("DELETE FROM wychodzace WHERE osoba = ?1 AND tresc ->> '$.r' = 'postep' AND tresc ->> '$.na' = ?2")?
            .execute(params![osoba, na.to_string()])?;
        Ok(())
    }

    pub fn wygasle(&self, teraz: i64) -> Result<Vec<Wychodzacy>> {
        let mut z = self.prepare_cached(&format!("SELECT {POLA} FROM wychodzace WHERE wygasa <= ?1 ORDER BY id"))?;
        Ok(z.query_map([teraz], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn najblizsze_wygasniecie(&self) -> Result<Option<i64>> {
        Ok(self.prepare_cached("SELECT min(wygasa) FROM wychodzace")?.query_row([], |r| r.get(0))?)
    }
}
