use anyhow::Result;
use rusqlite::{OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};
use wspolne::Klucz;

use crate::Widok;

impl Widok<'_> {
    pub fn ustawienie<T: DeserializeOwned>(&self, klucz: &str) -> Result<Option<T>> {
        let s: Option<String> =
            self.prepare_cached("SELECT wartosc FROM ustawienia WHERE klucz = ?1")?.query_row([klucz], |r| r.get(0)).optional()?;
        // Ustawienie z innej wersji programu, którego nie rozumiemy, liczy się jak brak ustawienia
        Ok(s.and_then(|s| serde_json::from_str(&s).ok()))
    }

    pub fn ustaw<T: Serialize>(&self, klucz: &str, wartosc: &T) -> Result<()> {
        self.prepare_cached("INSERT INTO ustawienia (klucz, wartosc) VALUES (?1, ?2) ON CONFLICT DO UPDATE SET wartosc = excluded.wartosc")?
            .execute(params![klucz, serde_json::to_string(wartosc)?])?;
        Ok(())
    }

    /// Prawda, gdy tego numeru od tego klucza jeszcze nie było. Od tej chwili już jest.
    pub fn nowy_numer(&self, klucz: &Klucz, nr: &wspolne::Nr) -> Result<bool> {
        Ok(self.prepare_cached("INSERT INTO numery (klucz, nr) VALUES (?1, ?2) ON CONFLICT DO NOTHING")?.execute(params![klucz.0, nr.0])? == 1)
    }

    pub fn zna_numer(&self, klucz: &Klucz, nr: &wspolne::Nr) -> Result<bool> {
        Ok(self.prepare_cached("SELECT 1 FROM numery WHERE klucz = ?1 AND nr = ?2")?.exists(params![klucz.0, nr.0])?)
    }

    /// Dopisuje zużycie limitu: `co` to „claude” albo „pliki”.
    pub fn zuzyj(&self, klucz: &Klucz, co: &str, kiedy: i64, ile: u64) -> Result<()> {
        self.prepare_cached("INSERT INTO zuzycie (klucz, co, kiedy, ile) VALUES (?1, ?2, ?3, ?4)")?
            .execute(params![klucz.0, co, kiedy, i64::try_from(ile).unwrap_or(i64::MAX)])?;
        self.prepare_cached("DELETE FROM zuzycie WHERE kiedy < ?1")?.execute([kiedy - 8 * wspolne::DOBA_MS])?;
        Ok(())
    }

    /// Ile razy i ile łącznie w podanym czasie, od jednej osoby albo od wszystkich.
    /// Wpisy późniejsze niż teraz zostały po źle ustawionym zegarze i się nie liczą.
    pub fn zuzyte(&self, klucz: Option<&Klucz>, co: &str, od: i64, teraz: i64) -> Result<(u64, u64)> {
        let (razy, ile): (i64, f64) = self
            .prepare_cached("SELECT count(*), total(ile) FROM zuzycie WHERE co = ?1 AND kiedy > ?2 AND kiedy <= ?4 AND (?3 IS NULL OR klucz = ?3)")?
            .query_row(params![co, od, klucz.map(|k| k.0), teraz], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok((razy.max(0) as u64, ile.max(0.0) as u64))
    }

    /// Ta rozmowa czytała już cudzy list.
    pub fn czyta_cudze(&self, sesja: &str) -> Result<bool> {
        Ok(self.prepare_cached("SELECT cudze FROM rozmowy WHERE sesja = ?1")?.query_row([sesja], |r| r.get(0)).optional()?.unwrap_or(false))
    }

    pub fn oznacz_cudze(&self, sesja: &str, kiedy: i64) -> Result<()> {
        self.prepare_cached(
            "INSERT INTO rozmowy (sesja, cudze, ostatnio) VALUES (?1, 1, ?2) ON CONFLICT DO UPDATE SET cudze = 1, ostatnio = excluded.ostatnio",
        )?
        .execute(params![sesja, kiedy])?;
        Ok(())
    }
}
