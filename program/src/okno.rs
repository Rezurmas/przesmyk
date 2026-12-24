//! Główne okno. Strona dostaje gotowy stan, a oddaje polecenia. Niczego nie liczy i niczego nie pamięta.

use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
};

use serde::Serialize;
use silnik::Silnik;
use tauri::{AppHandle, Monitor, PhysicalPosition, PhysicalRect, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::watch;
use wspolne::{
    kod::{self, Podpowiedz},
    okno::{Polecenie, StanOkna, Wynik},
    profil::Profil,
};

use crate::ikony;

pub const GLOWNE: &str = "glowne";
const SZEROKOSC: f64 = 384.0;
const WYSOKOSC: f64 = 660.0;
/// Tyle zostaje na laptopie z małym ekranem i dużym powiększeniem.
const NAJNIZEJ: f64 = 520.0;
/// Odstęp od brzegów ekranu, taki jak w oknach, które sam Windows otwiera przy zegarze.
const ODSTEP: f64 = 12.0;

pub struct Program {
    pub silnik: Silnik,
    pub stan: watch::Receiver<Arc<StanOkna>>,
}

/// Pliki upuszczone przed chwilą na okno. Ścieżki daje Windows, a strona mówi tylko, na kogo spadły.
#[derive(Default)]
pub struct Upuszczone(Mutex<Vec<PathBuf>>);

impl Upuszczone {
    pub fn zamien(&self, nowe: Vec<PathBuf>) -> Vec<PathBuf> {
        std::mem::replace(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()), nowe)
    }
}

/// Karta albo ikona przy zegarze prosi, żeby okno otworzyło się od razu na jednej sprawie.
#[derive(Serialize, Clone)]
pub struct Pokaz {
    pub sprawa: Option<i64>,
    pub odpisz: bool,
}

#[tauri::command]
pub fn stan(program: State<'_, Program>) -> StanOkna {
    let s = program.stan.borrow();
    StanOkna::clone(&s)
}

#[tauri::command]
pub async fn polecenie(program: State<'_, Program>, polecenie: Polecenie) -> Result<Wynik, ()> {
    Ok(program.silnik.polecenie(polecenie).await)
}

#[tauri::command]
pub fn podpowiedz(wpis: String) -> Podpowiedz {
    kod::podpowiedz(&wpis)
}

#[tauri::command]
pub async fn upuszczono(program: State<'_, Program>, upuszczone: State<'_, Upuszczone>, osoba: i64) -> Result<Wynik, ()> {
    Ok(program.silnik.wybrano_pliki(osoba, upuszczone.zamien(vec![])).await)
}

/// Prawy dolny róg ekranu, przy zegarze, i wysokość okna, która się tam mieści.
fn przy_zegarze(pole: &PhysicalRect<i32, u32>, skala: f64) -> (PhysicalPosition<i32>, f64) {
    let px = |x: f64| (x * skala).round() as i32;
    let wysokosc = (f64::from(pole.size.height) / skala - 2.0 * ODSTEP).clamp(NAJNIZEJ, WYSOKOSC);
    let (prawy, dolny) = (pole.position.x + pole.size.width as i32, pole.position.y + pole.size.height as i32);
    // Na bardzo niskim ekranie nie mieści się dół okna, a nie pasek z przyciskiem zamykania
    let gora = (dolny - px(wysokosc + ODSTEP)).max(pole.position.y);
    (PhysicalPosition::new(prawy - px(SZEROKOSC + ODSTEP), gora), wysokosc)
}

fn rog(m: Option<Monitor>) -> Option<(PhysicalPosition<i32>, f64)> {
    m.map(|m| przy_zegarze(m.work_area(), m.scale_factor()))
}

pub fn utworz(app: &AppHandle, profil: &Profil) -> tauri::Result<WebviewWindow> {
    let rog = rog(app.primary_monitor()?);
    let o = WebviewWindowBuilder::new(app, GLOWNE, WebviewUrl::App("index.html".into()))
        .title("Przesmyk")
        .icon(ikony::okna(app))?
        .inner_size(SZEROKOSC, rog.map_or(WYSOKOSC, |(_, wysokosc)| wysokosc))
        .min_inner_size(SZEROKOSC, NAJNIZEJ)
        .max_inner_size(SZEROKOSC, 2.0 * WYSOKOSC)
        .maximizable(false)
        // Pasek z nazwą rysuje strona. Cień zostaje, bo z nim Windows sam zaokrągla rogi i pozwala zmieniać wysokość.
        .decorations(false)
        .visible(false)
        // Przy cichym starcie razem z Windows klawiatura zostaje tam, gdzie była. Bierze ją dopiero `pokaz`.
        .focused(false)
        .data_directory(profil.folder_okien())
        .build()?;
    if let Some((miejsce, _)) = rog {
        postaw(&o, miejsce)?;
    }
    Ok(o)
}

/// Windows liczy położenie okna razem z niewidoczną ramką, za którą się je rozciąga.
fn postaw(o: &WebviewWindow, miejsce: PhysicalPosition<i32>) -> tauri::Result<()> {
    let (ramka, srodek) = (o.outer_position()?, o.inner_position()?);
    o.set_position(PhysicalPosition::new(miejsce.x + ramka.x - srodek.x, miejsce.y + ramka.y - srodek.y))
}

/// Okno zostaje tam, gdzie człowiek je przesunął, chyba że tego ekranu już nie ma.
fn na_ekranie(o: &WebviewWindow) -> tauri::Result<bool> {
    let (p, r) = (o.outer_position()?, o.outer_size()?);
    let pasek = (f64::from(p.x) + f64::from(r.width) / 2.0, f64::from(p.y) + 20.0 * o.scale_factor()?);
    Ok(o.monitor_from_point(pasek.0, pasek.1)?.is_some())
}

pub fn pokaz(o: &WebviewWindow) {
    let _ = o.unminimize();
    if !na_ekranie(o).unwrap_or(true)
        && let Some((miejsce, _)) = o.primary_monitor().ok().and_then(rog)
    {
        let _ = postaw(o, miejsce);
    }
    let _ = o.show();
    let _ = o.set_focus();
}

#[cfg(test)]
mod proby {
    use tauri::PhysicalSize;

    use super::*;

    #[test]
    fn staje_przy_zegarze_i_miesci_sie_na_ekranie() {
        for (pole, skala, miejsce, wysokosc) in [
            ((0, 0, 1920, 1032), 1.0, (1524, 360), 660.0),
            ((0, 0, 2560, 1368), 1.5, (1966, 360), 660.0),
            // Mały laptop: okno jest niższe
            ((0, 0, 1366, 708), 1.25, (871, 15), 542.4),
            // Jeszcze mniejszy: widać przynajmniej górę
            ((0, 0, 1280, 648), 1.5, (686, 0), 520.0),
            ((-1920, 200, 1920, 1040), 1.0, (-396, 568), 660.0),
        ] {
            let (x, y, w, h) = pole;
            let pole = PhysicalRect { position: PhysicalPosition::new(x, y), size: PhysicalSize::new(w, h) };
            assert_eq!(przy_zegarze(&pole, skala), (miejsce.into(), wysokosc), "{pole:?}");
        }
    }
}
