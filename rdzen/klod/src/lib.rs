//! Wszystko, co wie o Claude Code: dzwonienie do otwartej rozmowy, wtyczka i ograniczony Claude, który odpowiada znajomym.

mod dzwonek;
mod filtr;
mod lustro;
mod ograniczony;
#[cfg(test)]
mod testy;
mod wtyczka;

use std::{path::PathBuf, sync::Arc};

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
}

pub fn uruchom(k: KonfigKlod) -> Arc<dyn Klod> {
    wtyczka::odswiez(&k);
    Arc::new(Calosc { k: Arc::new(k), lustro: Default::default() })
}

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
        filtr::podejrzane(tekst)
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
