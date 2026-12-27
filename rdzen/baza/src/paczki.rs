use std::path::PathBuf;

use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use wspolne::{Nr, okno::Kierunek, protokol::Paczka};

use crate::{
    Widok,
    pytania::{kierunek, z_kierunku},
    slowa, z_json,
};

slowa!(StanPaczki {
    /// U nas: robimy spis plików.
    Spis = "spis",
    /// U nas: czeka na kliknięcie, zanim cokolwiek powiemy drugiej osobie.
    Zgoda = "zgoda",
    /// U nas: zapowiedziana, druga strona jeszcze nie zdecydowała. U nich czeka na człowieka albo miejsce.
    Zapowiedziana = "zapowiedziana",
    /// Do nas: czeka na decyzję człowieka.
    Pyta = "pyta",
    /// Trzy przesyłki od tej osoby już idą.
    Kolejka = "kolejka",
    /// Jest zgoda, dane mogą iść.
    Leci = "leci",
    Gotowa = "gotowa",
    Odrzucona = "odrzucona",
    Wycofana = "wycofana",
    Wygasla = "wygasla",
});

impl StanPaczki {
    pub fn otwarta(self) -> bool {
        !matches!(self, Self::Gotowa | Self::Odrzucona | Self::Wycofana | Self::Wygasla)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct PaczkaWBazie {
    pub co: Paczka,
    pub osoba: i64,
    pub kierunek: Kierunek,
    pub stan: StanPaczki,
    pub kiedy: i64,
    /// U nadawcy źródła, u odbiorcy gotowe pliki.
    pub sciezki: Vec<PathBuf>,
    pub sesja: Option<String>,
}

const POLA: &str = "nr, osoba, kierunek, nazwa, plikow, bajty, do_pytania, stan, kiedy, sciezki, sesja";

fn z_wiersza(r: &Row) -> rusqlite::Result<PaczkaWBazie> {
    Ok(PaczkaWBazie {
        co: Paczka {
            nr: Nr(r.get("nr")?),
            nazwa: r.get("nazwa")?,
            plikow: r.get::<_, i64>("plikow")?.max(0) as u64,
            bajty: r.get::<_, i64>("bajty")?.max(0) as u64,
            do_pytania: r.get::<_, Option<[u8; 16]>>("do_pytania")?.map(Nr),
        },
        osoba: r.get("osoba")?,
        kierunek: z_kierunku(r.get("kierunek")?),
        stan: r.get("stan")?,
        kiedy: r.get("kiedy")?,
        sciezki: z_json(&r.get::<_, String>("sciezki")?)?,
        sesja: r.get("sesja")?,
    })
}

impl Widok<'_> {
    pub fn dodaj_paczke(&self, p: &PaczkaWBazie) -> Result<()> {
        self.execute(
            "INSERT INTO paczki (nr, osoba, kierunek, nazwa, plikow, bajty, do_pytania, stan, kiedy, sciezki, sesja)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            params![
                p.co.nr.0,
                p.osoba,
                kierunek(p.kierunek),
                p.co.nazwa,
                i64::try_from(p.co.plikow).unwrap_or(i64::MAX),
                i64::try_from(p.co.bajty).unwrap_or(i64::MAX),
                p.co.do_pytania.map(|n| n.0),
                p.stan,
                p.kiedy,
                serde_json::to_string(&p.sciezki)?,
                p.sesja,
            ],
        )?;
        Ok(())
    }

    pub fn paczka(&self, nr: &Nr) -> Result<Option<PaczkaWBazie>> {
        Ok(self.prepare_cached(&format!("SELECT {POLA} FROM paczki WHERE nr = ?1"))?.query_row([nr.0], z_wiersza).optional()?)
    }

    /// Wszystkie niezakończone, od najstarszej.
    pub fn otwarte_paczki(&self) -> Result<Vec<PaczkaWBazie>> {
        let mut z = self.prepare_cached(&format!(
            "SELECT {POLA} FROM paczki WHERE stan NOT IN ('gotowa', 'odrzucona', 'wycofana', 'wygasla') ORDER BY kiedy, rowid"
        ))?;
        Ok(z.query_map([], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Skończone paczki wysłane z tej rozmowy, od najnowszej. Bez załączników, bo te należą do pytań.
    pub fn skonczone_paczki(&self, sesja: &str) -> Result<Vec<PaczkaWBazie>> {
        let mut z = self.prepare_cached(&format!(
            "SELECT {POLA} FROM paczki WHERE sesja = ?1 AND do_pytania IS NULL AND stan IN ('gotowa', 'odrzucona', 'wycofana', 'wygasla')
             ORDER BY kiedy DESC, rowid DESC"
        ))?;
        Ok(z.query_map([sesja], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn paczki_pytania(&self, pytanie: &Nr) -> Result<Vec<PaczkaWBazie>> {
        let mut z = self.prepare_cached(&format!("SELECT {POLA} FROM paczki WHERE do_pytania = ?1 ORDER BY kiedy, rowid"))?;
        Ok(z.query_map([pytanie.0], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    /// Zmienia stan i kasuje sprawę o tej paczce.
    pub fn stan_paczki(&self, nr: &Nr, stan: StanPaczki) -> Result<()> {
        self.prepare_cached("UPDATE paczki SET stan = ?2 WHERE nr = ?1")?.execute(params![nr.0, stan])?;
        self.prepare_cached("DELETE FROM sprawy WHERE nr = ?1 AND typ IN ('plik', 'wyslac', 'wygasl')")?.execute([nr.0])?;
        Ok(())
    }

    /// Zmienia sam stan. Sprawa „Wyślij” zostaje pod tym samym numerem, bo człowiek może ją właśnie klikać.
    pub fn stan_paczki_bez_spraw(&self, nr: &Nr, stan: StanPaczki) -> Result<()> {
        self.prepare_cached("UPDATE paczki SET stan = ?2 WHERE nr = ?1")?.execute(params![nr.0, stan])?;
        Ok(())
    }

    pub fn spis_paczki(&self, nr: &Nr, nazwa: &str, plikow: u64, bajty: u64) -> Result<()> {
        self.execute(
            "UPDATE paczki SET nazwa = ?2, plikow = ?3, bajty = ?4 WHERE nr = ?1",
            params![nr.0, nazwa, i64::try_from(plikow).unwrap_or(i64::MAX), i64::try_from(bajty).unwrap_or(i64::MAX)],
        )?;
        Ok(())
    }

    /// Prawda, gdy po podanej chwili przyszły tu czyjeś pliki. Późniejsze niż teraz zostały po źle ustawionym zegarze.
    pub fn przyszly_pliki(&self, od: i64, teraz: i64) -> Result<bool> {
        let mut z = self.prepare_cached("SELECT 1 FROM paczki WHERE kierunek = 0 AND stan = 'gotowa' AND kiedy > ?1 AND kiedy <= ?2")?;
        Ok(z.exists([od, teraz])?)
    }

    /// Odebrane pliki są już na miejscu. Od tej chwili liczy się ich czas, bo od zapowiedzi mogło minąć kilka dni.
    pub fn sciezki_paczki(&self, nr: &Nr, s: &[PathBuf], teraz: i64) -> Result<()> {
        self.execute("UPDATE paczki SET sciezki = ?2, kiedy = ?3 WHERE nr = ?1", params![nr.0, serde_json::to_string(s)?, teraz])?;
        Ok(())
    }
}
