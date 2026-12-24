/// Każde polecenie wymienione tutaj wymaga osobnego prawa w `capabilities/`. Bez tej listy każde okno mogłoby wszystko.
const POLECENIA: &[&str] = &["stan", "polecenie", "podpowiedz", "upuszczono", "pasek", "kartka", "z_karty"];

fn main() {
    let a = tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(POLECENIA));
    tauri_build::try_build(a).expect("nie przygotowałem okien");
}
