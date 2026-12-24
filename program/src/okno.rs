//! Główne okno. Strona dostaje gotowy stan, a oddaje polecenia. Niczego nie liczy i niczego nie pamięta.

use std::sync::Arc;

use serde::Serialize;
use silnik::Silnik;
use tauri::{AppHandle, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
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

pub struct Program {
    pub silnik: Silnik,
    pub stan: watch::Receiver<Arc<StanOkna>>,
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

pub fn utworz(app: &AppHandle, profil: &Profil) -> tauri::Result<WebviewWindow> {
    WebviewWindowBuilder::new(app, GLOWNE, WebviewUrl::App("index.html".into()))
        .title("Przesmyk")
        .icon(ikony::okna(app))?
        .inner_size(SZEROKOSC, WYSOKOSC)
        .min_inner_size(SZEROKOSC, NAJNIZEJ)
        .max_inner_size(SZEROKOSC, 2.0 * WYSOKOSC)
        .maximizable(false)
        // Pasek z nazwą rysuje strona. Cień zostaje, bo z nim Windows sam zaokrągla rogi i pozwala zmieniać wysokość.
        .decorations(false)
        .visible(false)
        // Przy cichym starcie razem z Windows klawiatura zostaje tam, gdzie była. Bierze ją dopiero `pokaz`.
        .focused(false)
        .data_directory(profil.dane.join("okna"))
        .build()
}

pub fn pokaz(o: &WebviewWindow) {
    let _ = o.unminimize();
    let _ = o.show();
    let _ = o.set_focus();
}
