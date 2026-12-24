//! Ikona przy zegarze i jej krótkie menu.

use silnik::Silnik;
use tauri::{
    AppHandle, Manager, Wry,
    menu::{MenuBuilder, MenuItem, MenuItemBuilder},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
};
use wspolne::okno::{Polecenie, StanOkna};

use crate::{ikony, okno};

const IKONA: &str = "zegar";

pub struct Ikona {
    app: AppHandle,
    pauza: MenuItem<Wry>,
    kropka: bool,
}

pub fn postaw(app: &AppHandle, silnik: &Silnik) -> tauri::Result<Ikona> {
    let pauza = MenuItemBuilder::with_id("pauza", "Wstrzymaj wszystko").build(app)?;
    let menu = MenuBuilder::new(app).text("otworz", "Otwórz Przesmyk").item(&pauza).separator().text("zakoncz", "Zakończ").build()?;
    let silnik = silnik.clone();
    TrayIconBuilder::with_id(IKONA)
        .icon(ikony::zegara(app, false))
        .tooltip("Przesmyk")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, e| {
            let co = match e.id().as_ref() {
                "otworz" => return pokaz(app),
                "pauza" => Polecenie::WstrzymajWszystko { tak: !app.state::<okno::Program>().stan.borrow().pauza },
                "zakoncz" => Polecenie::Zakoncz,
                _ => return,
            };
            let silnik = silnik.clone();
            tauri::async_runtime::spawn(async move { silnik.polecenie(co).await });
        })
        .on_tray_icon_event(|t, e| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
                pokaz(t.app_handle());
            }
        })
        .build(app)?;
    Ok(Ikona { app: app.clone(), pauza, kropka: false })
}

fn pokaz(app: &AppHandle) {
    if let Some(o) = app.get_webview_window(okno::GLOWNE) {
        okno::pokaz(&o);
    }
}

/// Po zakończonym programie Windows zostawia martwą ikonę, dopóki ktoś nie najedzie na nią myszą.
pub fn schowaj(app: &AppHandle) {
    app.remove_tray_by_id(IKONA);
}

impl Ikona {
    pub fn odswiez(&mut self, s: &StanOkna) {
        let _ = self.pauza.set_text(if s.pauza { "Wznów wszystko" } else { "Wstrzymaj wszystko" });
        let czeka = s.czeka.len();
        let opis = match (s.pauza, czeka) {
            (true, _) => "Przesmyk, wszystko wstrzymane".to_owned(),
            (_, 0) => "Przesmyk".to_owned(),
            (_, n) => format!("Przesmyk, czeka na Ciebie: {n}"),
        };
        if let Some(t) = self.app.tray_by_id(IKONA) {
            let _ = t.set_tooltip(Some(opis));
            // Podczas przesyłania plików stan zmienia się kilka razy na sekundę, a ikona prawie nigdy
            if self.kropka != (czeka > 0) {
                self.kropka = czeka > 0;
                let _ = t.set_icon(Some(ikony::zegara(&self.app, self.kropka)));
            }
        }
    }
}
