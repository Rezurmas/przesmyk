use std::path::PathBuf;

use anyhow::Result;
use rusqlite::{OptionalExtension, Row, params};
use wspolne::{
    Klucz,
    okno::{Strona, Tryb},
    styki::{PunktZnany, Znajomy},
};

use crate::{Widok, na_slowo, ze_slowa};

#[derive(Clone, Debug, PartialEq)]
pub struct Osoba {
    pub id: i64,
    pub klucz: Klucz,
    pub kod: String,
    pub imie: String,
    pub dom: PunktZnany,
    pub drzwi: PunktZnany,
    pub przekaznik: Option<String>,
    pub stop: bool,
    pub tryb: Tryb,
    pub folder: Option<PathBuf>,
    pub czyta: bool,
    pub wpuszcza: bool,
    pub strona: Strona,
    pub limit_mbit: Option<u32>,
    pub zgoda: i64,
    pub seria: u32,
    pub ostatni_moj: i64,
    pub klik: i64,
}

pub struct NowaOsoba {
    pub klucz: Klucz,
    pub kod: String,
    pub imie: String,
    pub dom: PunktZnany,
    pub drzwi: PunktZnany,
    pub przekaznik: Option<String>,
    pub strona: Strona,
    pub poznany: i64,
}

const POLA: &str = "id, klucz, kod, imie, dom, dom_wersja, drzwi, drzwi_wersja, przekaznik, stop, tryb, folder, czyta, wpuszcza, \
                    strona, limit_mbit, zgoda, seria, ostatni_moj, klik";

fn z_wiersza(r: &Row) -> rusqlite::Result<Osoba> {
    let punkt = |p: &str, w: &str| -> rusqlite::Result<PunktZnany> {
        Ok(PunktZnany { punkt: Klucz(r.get(p)?), wersja: r.get::<_, i64>(w)?.max(0) as u64 })
    };
    Ok(Osoba {
        id: r.get("id")?,
        klucz: Klucz(r.get("klucz")?),
        kod: r.get("kod")?,
        imie: r.get("imie")?,
        dom: punkt("dom", "dom_wersja")?,
        drzwi: punkt("drzwi", "drzwi_wersja")?,
        przekaznik: r.get("przekaznik")?,
        stop: r.get("stop")?,
        tryb: ze_slowa(r, "tryb")?,
        folder: r.get::<_, Option<String>>("folder")?.map(PathBuf::from),
        czyta: r.get("czyta")?,
        wpuszcza: r.get("wpuszcza")?,
        strona: ze_slowa(r, "strona")?,
        limit_mbit: r.get("limit_mbit")?,
        zgoda: r.get("zgoda")?,
        seria: r.get("seria")?,
        ostatni_moj: r.get("ostatni_moj")?,
        klik: r.get("klik")?,
    })
}

impl Osoba {
    pub fn znajomy(&self, wszyscy_wstrzymani: bool) -> Znajomy {
        Znajomy {
            klucz: self.klucz,
            dom: self.dom,
            drzwi: self.drzwi,
            przekaznik: self.przekaznik.clone(),
            wstrzymany: self.stop || wszyscy_wstrzymani,
        }
    }
}

impl Widok<'_> {
    pub fn osoby(&self) -> Result<Vec<Osoba>> {
        let mut z = self.prepare_cached(&format!("SELECT {POLA} FROM osoby ORDER BY id"))?;
        Ok(z.query_map([], z_wiersza)?.collect::<rusqlite::Result<_>>()?)
    }

    pub fn osoba(&self, id: i64) -> Result<Option<Osoba>> {
        Ok(self.prepare_cached(&format!("SELECT {POLA} FROM osoby WHERE id = ?1"))?.query_row([id], z_wiersza).optional()?)
    }

    pub fn osoba_klucza(&self, k: &Klucz) -> Result<Option<Osoba>> {
        Ok(self.prepare_cached(&format!("SELECT {POLA} FROM osoby WHERE klucz = ?1"))?.query_row([k.0], z_wiersza).optional()?)
    }

    /// Ten sam klucz poznany drugi raz zaczyna od zera: stary kontakt znika razem ze zgodami, listami i folderem.
    pub fn dodaj_osobe(&self, o: &NowaOsoba) -> Result<i64> {
        self.execute("DELETE FROM osoby WHERE klucz = ?1", [o.klucz.0])?;
        self.execute(
            "INSERT INTO osoby (klucz, kod, imie, dom, dom_wersja, drzwi, drzwi_wersja, przekaznik, strona, poznany)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
                o.klucz.0,
                o.kod,
                o.imie,
                o.dom.punkt.0,
                o.dom.wersja as i64,
                o.drzwi.punkt.0,
                o.drzwi.wersja as i64,
                o.przekaznik,
                na_slowo(&o.strona),
                o.poznany
            ],
        )?;
        Ok(self.last_insert_rowid())
    }

    pub fn usun_osobe(&self, id: i64) -> Result<bool> {
        Ok(self.execute("DELETE FROM osoby WHERE id = ?1", [id])? == 1)
    }

    pub fn nazwij(&self, id: i64, imie: &str) -> Result<()> {
        self.execute("UPDATE osoby SET imie = ?2 WHERE id = ?1", params![id, imie])?;
        Ok(())
    }

    /// Zmienia tryb i folder. Każda taka zmiana unieważnia zgodę, z którą przyszły czekające pytania.
    pub fn ustaw_tryb(&self, id: i64, tryb: Tryb, folder: Option<&std::path::Path>) -> Result<()> {
        self.execute(
            "UPDATE osoby SET tryb = ?2, folder = ?3, zgoda = zgoda + 1 WHERE id = ?1",
            params![id, na_slowo(&tryb), folder.map(|f| f.to_string_lossy())],
        )?;
        Ok(())
    }

    pub fn wstrzymaj(&self, id: i64, tak: bool) -> Result<()> {
        self.execute("UPDATE osoby SET stop = ?2, zgoda = zgoda + 1 WHERE id = ?1", params![id, tak])?;
        Ok(())
    }

    /// Wstrzymanie wszystkich: ustawienia osób zostają, ale zgody wszystkich tracą ważność.
    pub fn uniewaznij_zgody(&self) -> Result<()> {
        self.execute("UPDATE osoby SET zgoda = zgoda + 1", [])?;
        Ok(())
    }

    pub fn ustaw_czyta(&self, id: i64, tak: bool) -> Result<()> {
        self.execute("UPDATE osoby SET czyta = ?2 WHERE id = ?1", params![id, tak])?;
        Ok(())
    }
    pub fn ustaw_wpuszcza(&self, id: i64, tak: bool) -> Result<()> {
        self.execute("UPDATE osoby SET wpuszcza = ?2 WHERE id = ?1", params![id, tak])?;
        Ok(())
    }
    pub fn ustaw_strone(&self, id: i64, s: Strona) -> Result<()> {
        self.execute("UPDATE osoby SET strona = ?2 WHERE id = ?1", params![id, na_slowo(&s)])?;
        Ok(())
    }
    pub fn ustaw_limit_mbit(&self, id: i64, mbit: Option<u32>) -> Result<()> {
        self.execute("UPDATE osoby SET limit_mbit = ?2 WHERE id = ?1", params![id, mbit])?;
        Ok(())
    }

    /// Nowszy punkt albo inny przekaźnik. Starszej wersji punktu nie zapisuje.
    pub fn ustaw_adres(&self, k: &Klucz, dom: Option<PunktZnany>, drzwi: Option<PunktZnany>, przekaznik: Option<&str>) -> Result<()> {
        if let Some(p) = dom {
            self.execute(
                "UPDATE osoby SET dom = ?2, dom_wersja = ?3 WHERE klucz = ?1 AND dom_wersja <= ?3",
                params![k.0, p.punkt.0, p.wersja as i64],
            )?;
        }
        if let Some(p) = drzwi {
            self.execute(
                "UPDATE osoby SET drzwi = ?2, drzwi_wersja = ?3 WHERE klucz = ?1 AND drzwi_wersja <= ?3",
                params![k.0, p.punkt.0, p.wersja as i64],
            )?;
        }
        if let Some(p) = przekaznik {
            self.execute("UPDATE osoby SET przekaznik = ?2 WHERE klucz = ?1", params![k.0, p])?;
        }
        Ok(())
    }

    /// Człowiek kliknął coś w sprawie tej osoby.
    pub fn klik(&self, id: i64, kiedy: i64) -> Result<()> {
        self.prepare_cached("UPDATE osoby SET klik = max(klik, ?2) WHERE id = ?1")?.execute([id, kiedy])?;
        Ok(())
    }

    /// Po naszym liście i po cudzym, którego nie pisał człowiek. Zwraca, ile ich już jest z rzędu bez człowieka.
    /// Nasz list zużywa wcześniejsze kliknięcie, także to z datą z przyszłości, gdy zegar się wtedy spieszył.
    pub fn policz_list(&self, id: i64, czlowiek: bool, moj: Option<i64>) -> Result<u32> {
        Ok(self
            .prepare_cached(
                "UPDATE osoby SET seria = CASE WHEN ?2 THEN 1 ELSE seria + 1 END, ostatni_moj = coalesce(?3, ostatni_moj),
                 klik = min(klik, coalesce(?3, klik))
                 WHERE id = ?1 RETURNING seria",
            )?
            .query_row(params![id, czlowiek, moj], |r| r.get(0))
            .optional()?
            .unwrap_or(0))
    }

    pub fn zeruj_serie(&self, id: i64) -> Result<()> {
        self.execute("UPDATE osoby SET seria = 0 WHERE id = ?1", [id])?;
        Ok(())
    }
}
