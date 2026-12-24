//! Ta sama ikona w rozmiarze dobranym do powiększenia ekranu, żeby Windows niczego nie rozciągał ani nie ściskał.
//! Obrazki robi `narzedzia/ikony.mjs`.

use tauri::{AppHandle, image::Image, include_image};

fn wybierz(app: &AppHandle, obrazy: [Image<'static>; 4]) -> Image<'static> {
    let skala = app.primary_monitor().ok().flatten().map_or(1.0, |m| m.scale_factor());
    let [a, b, c, d] = obrazy;
    if skala < 1.2 {
        a
    } else if skala < 1.45 {
        b
    } else if skala < 1.8 {
        c
    } else {
        d
    }
}

pub fn okna(app: &AppHandle) -> Image<'static> {
    wybierz(app, [include_image!("icons/okno-32.png"), include_image!("icons/okno-40.png"), include_image!("icons/okno-48.png"), include_image!("icons/okno-64.png")])
}

pub fn zegara(app: &AppHandle, czeka: bool) -> Image<'static> {
    if czeka {
        wybierz(app, [include_image!("icons/zegar-16-czeka.png"), include_image!("icons/zegar-20-czeka.png"), include_image!("icons/zegar-24-czeka.png"), include_image!("icons/zegar-32-czeka.png")])
    } else {
        wybierz(app, [include_image!("icons/zegar-16.png"), include_image!("icons/zegar-20.png"), include_image!("icons/zegar-24.png"), include_image!("icons/zegar-32.png")])
    }
}
