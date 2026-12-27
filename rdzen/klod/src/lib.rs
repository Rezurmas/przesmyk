//! Wszystko, co wie o Claude Code: dzwonienie do otwartej rozmowy, wtyczka i ograniczony Claude, który odpowiada znajomym.

mod dzwonek;
mod filtr;
mod hasla;
mod lustro;
mod ograniczony;
#[cfg(test)]
mod testy;
mod wtyczka;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
    time::SystemTime,
};

use async_trait::async_trait;
use tokio::sync::Mutex;
use wspolne::{
    okno::Wtyczka,
    rura::Skrzynka,
    styki::{BladKlod, Klod, Zadanie},
};

pub struct KonfigKlod {
    /// Tu powstają kopie folderów. Ścieżka nie zdradza nazwy użytkownika.
    pub lustro: PathBuf,
    /// Tu leżą pliki wtyczki.
    pub wtyczka: PathBuf,
    /// Program `przesmyk-mcp.exe`.
    pub mcp: PathBuf,
    /// Program `claude`. Puste: szukamy sami.
    pub claude: Option<PathBuf>,
    /// Dodatkowe zmienne dla Claude'a. Tylko dla prób.
    pub zmienne: Vec<(String, String)>,
}

struct Calosc {
    k: Arc<KonfigKlod>,
    /// Lustro zmienia się tylko wtedy, gdy nikt go nie czyta. Przerwane kopiowanie trzyma je do swojego końca.
    lustro: Arc<Mutex<()>>,
    /// Program, którego wersja już wystarczyła: ścieżka, chwila zmiany i rozmiar. Po aktualizacji sprawdzamy od nowa.
    sprawdzony: Mutex<Option<(PathBuf, SystemTime, u64)>>,
}

impl Calosc {
    async fn sprawdz_wersje(&self, claude: &Path) -> Result<(), BladKlod> {
        let ten = std::fs::metadata(claude).and_then(|m| Ok((claude.to_owned(), m.modified()?, m.len()))).ok();
        let mut sprawdzony = self.sprawdzony.lock().await;
        if ten.is_none() || *sprawdzony != ten {
            ograniczony::sprawdz_wersje(claude, &self.k.zmienne, ograniczony::NA_WERSJE).await?;
            *sprawdzony = ten;
        }
        Ok(())
    }
}

pub fn uruchom(k: KonfigKlod) -> Arc<dyn Klod> {
    wtyczka::odswiez(&k);
    let lustro = k.lustro.clone();
    // Bywa w nim dwadzieścia tysięcy plików, a program ma ruszyć od razu
    std::thread::spawn(move || usun_stare_lustro(&lustro));
    Arc::new(Calosc { k: Arc::new(k), lustro: Default::default(), sprawdzony: Default::default() })
}

pub use lustro::usun_stare as usun_stare_lustro;

fn inny(co: &str, e: impl std::fmt::Display) -> BladKlod {
    tracing::warn!(blad = %e, "{co}");
    BladKlod::Inny(co.to_owned())
}

#[async_trait]
impl Klod for Calosc {
    async fn zadzwon(&self, dokad: Skrzynka, zdanie: String) -> Result<(), BladKlod> {
        dzwonek::zadzwon(&dokad, &zdanie).await
    }

    async fn odpowiedz(&self, z: Zadanie) -> Result<String, BladKlod> {
        let claude = wtyczka::claude(&self.k).ok_or(BladKlod::Brak)?;
        self.sprawdz_wersje(&claude).await?;
        let straz = self.lustro.clone().lock_owned().await;
        let cel = self.k.lustro.join(z.osoba.to_string());
        let (korzen, gdzie, folder, pliki) = (self.k.lustro.clone(), cel.clone(), z.folder.clone(), z.zalaczniki.clone());
        // Strażnik wchodzi do środka: porzucone zadanie dokopiuje, zanim następne ruszy to samo lustro
        let (_straz, wynik) = tokio::task::spawn_blocking(move || (straz, lustro::przygotuj(&korzen, &gdzie, &folder, &pliki)))
            .await
            .map_err(|e| inny("Nie udało się przygotować kopii folderu.", e))?;
        wynik?;
        let zmienne = &self.k.zmienne;
        let (wlasciciel, tekst) = tokio::try_join!(
            filtr::Wlasciciel::poznaj(&claude, zmienne),
            ograniczony::zapytaj(&claude, &cel, &z.pytanie, !z.zalaczniki.is_empty(), zmienne),
        )?;
        wlasciciel.przepusc(&tekst, &cel)
    }

    async fn usun_lustro(&self, osoba: i64) {
        let _straz = self.lustro.lock().await;
        let cel = self.k.lustro.join(osoba.to_string());
        let _ = tokio::task::spawn_blocking(move || lustro::usun(&cel)).await;
    }

    fn podejrzane(&self, tekst: &str) -> bool {
        hasla::podejrzane(tekst)
    }

    async fn wtyczka(&self) -> Wtyczka {
        let k = self.k.clone();
        tokio::task::spawn_blocking(move || wtyczka::stan(&k)).await.unwrap_or(Wtyczka::Brak)
    }
    async fn dodaj_wtyczke(&self) -> Result<(), BladKlod> {
        wtyczka::dodaj(&self.k).await
    }
    async fn odlacz_wtyczke(&self) -> Result<(), BladKlod> {
        wtyczka::odlacz(&self.k).await
    }
}
