//! Przejście przy brzegu ekranu. Jedno okno rysuje wszystko i przepuszcza kliknięcia. Drugie to sam środek papieru:
//! leży dokładnie na narysowanej karcie i przyjmuje kliknięcia, ale nie zabiera klawiatury.
//! Oba powstają przy starcie, czekają gotowe poza ekranem i tylko się przesuwają, więc pierwszy obraz jest po kilku milisekundach.

use std::{
    sync::{Mutex, PoisonError},
    time::Duration,
};

use serde_json::{Value, json};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::mpsc;
use windows_sys::Win32::{
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
        WindowsAndMessaging::{
            GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_SHOWWINDOW, SetWindowLongPtrW,
            SetWindowPos, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
        },
    },
};
use wspolne::{
    okno::{Ruch, Strona, ZKarty},
    profil::Profil,
};

use crate::okno::Program;

pub const PRZEJSCIE: &str = "przejscie";
pub const KARTA: &str = "karta";
const ZA_EKRANEM: i32 = -20_000;
// Wszystkie wymiary dzielą się przez 4, więc przy powiększeniu 125, 150 i 175 procent wypadają w całych pikselach
const PASEK: (f64, f64) = (560.0, 720.0);
const PAPIER: (f64, f64) = (352.0, 208.0);
/// Tyle zostaje między brzegiem ekranu a rozłożoną kartą. To samo miejsce liczy `ruch.js`.
const ODSTEP: f64 = 88.0;

#[derive(Clone, Copy)]
struct Ekran {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    skala: f64,
}

impl Ekran {
    fn px(&self, v: f64) -> i32 {
        (v * self.skala).round() as i32
    }

    /// Położenie i wymiary paska: przy brzegu, w połowie wysokości.
    fn pasek(&self, s: Strona) -> [i32; 4] {
        let w = self.px(PASEK.0);
        let x = if s == Strona::Lewa { self.x } else { self.x + self.w - w };
        [x, self.y + self.h / 2 - self.px(PASEK.1 / 2.0), w, self.px(PASEK.1)]
    }

    fn karta(&self, s: Strona) -> [i32; 4] {
        let [x, y, ..] = self.pasek(s);
        let dx = if s == Strona::Lewa { ODSTEP } else { PASEK.0 - ODSTEP - PAPIER.0 };
        [x + self.px(dx), y + self.px((PASEK.1 - PAPIER.1) / 2.0), self.px(PAPIER.0), self.px(PAPIER.1)]
    }
}

/// Ekran, na którym właśnie ktoś pracuje, czyli ten z aktywnym oknem.
fn ekran() -> Ekran {
    // SAFETY: system dostaje tylko wskaźniki na zmienne z tej funkcji, a uchwyt ekranu nie wymaga zwalniania
    unsafe {
        let m = MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY);
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        GetMonitorInfoW(m, &mut i);
        let (mut dx, mut dy) = (96, 96);
        GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let r = i.rcMonitor;
        Ekran { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, skala: f64::from(dx) / 96.0 }
    }
}

/// Gra, film albo prezentacja na pełnym ekranie.
fn pelny_ekran() -> bool {
    let mut s = 0;
    // SAFETY: wskaźnik na zmienną z tej funkcji
    unsafe { SHQueryUserNotificationState(&mut s) };
    matches!(s, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
}

/// Gdzie stoi pasek i który raz z rzędu ktoś ruszał kartę.
#[derive(Default)]
pub struct Miejsce(Mutex<(Option<(Ekran, Strona)>, u64)>);

impl Miejsce {
    fn z<T>(&self, f: impl FnOnce(&mut (Option<(Ekran, Strona)>, u64)) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

pub fn utworz(app: &AppHandle, profil: &Profil) -> tauri::Result<()> {
    let e = ekran();
    for (nazwa, (w, h)) in [(KARTA, PAPIER), (PRZEJSCIE, PASEK)] {
        let o = WebviewWindowBuilder::new(app, nazwa, WebviewUrl::App(format!("{nazwa}.html").into()))
            .title("Przesmyk")
            .decorations(false)
            .transparent(true)
            .shadow(false)
            .always_on_top(true)
            .skip_taskbar(true)
            .focused(false)
            .focusable(false)
            .resizable(false)
            .visible(false)
            .data_directory(profil.dane.join("okna"))
            .build()?;
        o.set_size(PhysicalSize::new(e.px(w), e.px(h)))?;
        o.set_position(PhysicalPosition::new(ZA_EKRANEM, ZA_EKRANEM))?;
        if nazwa == PRZEJSCIE {
            o.set_ignore_cursor_events(true)?;
        }
        // Zwykłe `show` oddałoby klawiaturę oknu, którego nikt nie widzi. Oba nie mają też czego szukać pod Alt+Tab.
        if let Ok(h) = o.hwnd() {
            // SAFETY: uchwyt należy do okna utworzonego przed chwilą
            unsafe {
                let styl = GetWindowLongPtrW(h.0 as _, GWL_EXSTYLE) as u32;
                SetWindowLongPtrW(h.0 as _, GWL_EXSTYLE, ((styl & !WS_EX_APPWINDOW) | WS_EX_TOOLWINDOW) as isize);
            }
        }
        przesun(app, nazwa, None);
    }
    Ok(())
}

/// Bez zabierania klawiatury i zawsze na sam wierzch, bo inne okno „zawsze na wierzchu” mogło nas zasłonić.
fn przesun(app: &AppHandle, okno: &str, dokad: Option<[i32; 4]>) {
    let Some(h) = app.get_webview_window(okno).and_then(|w| w.hwnd().ok()) else { return };
    let ([x, y, s, w], f) = dokad.map_or(([ZA_EKRANEM, ZA_EKRANEM, 0, 0], SWP_NOSIZE), |d| (d, 0));
    // SAFETY: uchwyt należy do naszego okna, a system niczego po tym wywołaniu nie trzyma
    unsafe { SetWindowPos(h.0 as _, HWND_TOPMOST, x, y, s, w, f | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW) };
}

pub async fn prowadz(app: AppHandle, mut ruch: mpsc::UnboundedReceiver<Ruch>) {
    while let Some(r) = ruch.recv().await {
        // Co czeka na człowieka, i tak zostaje w oknie, a przy zegarze stoi kropka. List, którego nie pokazujemy,
        // zamyka za to szparę po pytaniu, bo silnik nie powie już o niej ani słowa.
        let cisza = pelny_ekran() && !matches!(r, Ruch::Schowaj | Ruch::Domknij);
        let _ = app.emit_to(PRZEJSCIE, "ruch", if cisza { &Ruch::Domknij } else { &r });
    }
}

/// Pasek staje przy brzegu ekranu albo odjeżdża poza ekran.
#[tauri::command]
pub fn pasek(app: AppHandle, miejsce: State<'_, Miejsce>, strona: Option<Strona>) {
    let m = miejsce.z(|m| {
        // Dopóki coś leży na ekranie, zostaje na nim, nawet gdy ktoś przeszedł na drugi monitor
        m.0 = strona.map(|s| (m.0.map_or_else(ekran, |(e, _)| e), s));
        m.0
    });
    przesun(&app, PRZEJSCIE, m.map(|(e, s)| e.pasek(s)));
}

/// Treść karty jej okno rysuje jeszcze poza ekranem. Z `poloz` staje na narysowanym papierze, a bez treści znika.
#[tauri::command]
pub fn kartka(app: AppHandle, miejsce: State<'_, Miejsce>, karta: Option<Value>, poloz: bool) {
    let (m, numer) = miejsce.z(|m| {
        m.1 += 1;
        *m
    });
    let _ = app.emit_to(KARTA, "kartka", json!({ "karta": karta, "poloz": poloz }));
    if let (true, Some((e, s))) = (poloz, m) {
        przesun(&app, KARTA, Some(e.karta(s)));
    } else if karta.is_none() {
        // Najpierw okno maluje się na pusto. Inaczej przy następnej karcie mignęłaby w nim poprzednia.
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(50)).await;
            if app.state::<Miejsce>().z(|m| m.1 == numer) {
                przesun(&app, KARTA, None);
            }
        });
    }
}

#[tauri::command]
pub fn z_karty(program: State<'_, Program>, polecenie: ZKarty) {
    program.silnik.z_karty(polecenie);
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn karta_lezy_na_papierze() {
        for skala in [1.0, 1.25, 1.5, 1.75, 2.0] {
            let e = Ekran { x: -1920, y: 40, w: 2560, h: 1440, skala };
            let px = |v: f64| {
                assert_eq!((v * skala).fract(), 0.0, "{v} przy {skala}");
                (v * skala) as i32
            };
            for s in [Strona::Prawa, Strona::Lewa] {
                let ([px0, py, pw, ph], [kx, ky, kw, kh]) = (e.pasek(s), e.karta(s));
                assert_eq!((pw, ph, kw, kh), (px(560.0), px(720.0), px(352.0), px(208.0)));
                assert_eq!(ky + kh / 2, py + ph / 2);
                let brzeg = if s == Strona::Lewa { kx - e.x } else { e.x + e.w - (kx + kw) };
                assert_eq!(brzeg, px(88.0));
                assert!(px0 >= e.x && px0 + pw <= e.x + e.w);
            }
        }
    }
}
