//! Główne okno. Strona dostaje gotowy stan, a oddaje polecenia. Niczego nie liczy i niczego nie pamięta.

use std::sync::Arc;

use serde::Serialize;
use silnik::Silnik;
use tauri::{AppHandle, Monitor, PhysicalPosition, PhysicalRect, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder};
use tokio::sync::watch;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{INPUT, INPUT_MOUSE, SendInput},
        Shell::{DefSubclassProc, SetWindowSubclass},
        WindowsAndMessaging::{SC_KEYMENU, SetForegroundWindow, WM_SYSCOMMAND},
    },
};
use wspolne::{
    kod::{self, Podpowiedz},
    okno::{Polecenie, StanOkna, Wynik},
    profil::Profil,
};

use crate::{ikony, upuszczanie};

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
        // Pliki przyjmuje strona. Bez tego upuszczony plik mógłby się otworzyć zamiast niej.
        .disable_drag_drop_handler()
        .on_navigation(|u| u.host_str() == Some("tauri.localhost"))
        .build()?;
    upuszczanie::przyjmuj(&o)?;
    // SAFETY: jesteśmy w wątku tego okna, a funkcja żyje tak długo jak program
    unsafe { SetWindowSubclass(o.hwnd()?.0 as _, Some(bez_menu), 1, 0) };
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

/// Sam Alt otwiera w Windows menu okna. U nas nie byłoby go widać, a cały program stałby do następnego kliknięcia.
/// Alt ze spacją przychodzi z kodem spacji i działa jak wszędzie.
unsafe extern "system" fn bez_menu(h: HWND, co: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
    if co == WM_SYSCOMMAND && w & 0xFFF0 == SC_KEYMENU as usize && l == 0 {
        return 0;
    }
    // SAFETY: to samo wywołanie, które dostaliśmy od Windows
    unsafe { DefSubclassProc(h, co, w, l) }
}

/// Windows wpuszcza na wierzch tylko program, który ostatni dostał coś od klawiatury albo myszy.
/// `set_focus` z biblioteki naciska w tym celu Alt, a ten trafia do programu, w którym człowiek właśnie pracuje.
/// Puste zdarzenie myszy daje to samo prawo i niczego nie rusza.
fn na_wierzch(o: &WebviewWindow) {
    let Ok(h) = o.hwnd() else { return };
    let puste = INPUT { r#type: INPUT_MOUSE, ..Default::default() };
    // SAFETY: jedno zdarzenie podanej wielkości i uchwyt naszego okna
    unsafe {
        SendInput(1, &puste, size_of::<INPUT>() as i32);
        SetForegroundWindow(h.0 as _);
    }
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
    // Ta sama kolejka co `show`, więc okno jest już wtedy na ekranie
    let to = o.clone();
    let _ = o.run_on_main_thread(move || na_wierzch(&to));
}

#[cfg(test)]
mod proby {
    use std::ptr::{null, null_mut};

    use tauri::PhysicalSize;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, SendMessageW};

    use super::*;

    /// Windows, gdy dostanie sam Alt, zatrzymuje cały program w menu, którego nie widać.
    #[test]
    fn sam_alt_nie_dochodzi_do_windows() {
        unsafe extern "system" fn pod_spodem(h: HWND, co: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
            if co == WM_SYSCOMMAND { 7 } else { unsafe { DefSubclassProc(h, co, w, l) } }
        }
        let klasa: Vec<u16> = "STATIC\0".encode_utf16().collect();
        // SAFETY: niewidoczne okno tej próby, używane i zamykane w jednym wątku
        unsafe {
            let h = CreateWindowExW(0, klasa.as_ptr(), null(), 0, 0, 0, 9, 9, null_mut(), null_mut(), null_mut(), null());
            assert!(!h.is_null());
            SetWindowSubclass(h, Some(pod_spodem), 1, 0);
            SetWindowSubclass(h, Some(bez_menu), 2, 0);
            let z_kodem = |l| SendMessageW(h, WM_SYSCOMMAND, SC_KEYMENU as usize, l);
            assert_eq!((z_kodem(0), z_kodem(b' ' as isize)), (0, 7));
            DestroyWindow(h);
        }
    }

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
