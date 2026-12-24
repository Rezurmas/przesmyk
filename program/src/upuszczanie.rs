//! Pliki upuszczone na okno. Na kogo spadły, wie strona, a gdzie leżą na dysku, wie tylko przeglądarka, która ją rysuje.
//!
//! Gotowa obsługa z biblioteki okien tu nie działa: podpina się pod okno programu, a Windows szuka odbiorcy
//! w oknie przeglądarki, które należy do innego procesu, więc od razu odmawia.

use std::path::PathBuf;

use tauri::{AppHandle, Manager, WebviewWindow};
use webview2_com::{
    Microsoft::Web::WebView2::Win32::{
        ICoreWebView2Controller, ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebMessageReceivedEventArgs2,
    },
    WebMessageReceivedEventHandler, take_pwstr,
};
use windows_core::{Interface, PWSTR, Result};
use wspolne::okno::Wynik;

use crate::{oddaj, okno::Program};

/// Tak zaczyna się wiadomość strony, dalej jest numer osoby, a pliki idą obok jako dołączone rzeczy. To musi być napis:
/// na obiekcie biblioteka okien zwraca błąd i przeglądarka nie woła już nikogo po niej.
const UPUSZCZONE: &str = "upuszczone:";
const BEZ_MIEJSCA: &str = "Nie wiadomo, gdzie te pliki leżą na dysku. Zapisz je w folderze i użyj przycisku „Wyślij plik”.";

pub fn przyjmuj(o: &WebviewWindow) -> tauri::Result<()> {
    let app = o.app_handle().clone();
    o.with_webview(move |w| {
        if let Err(e) = sluchaj(&w.controller(), app) {
            tracing::warn!(blad = %e, "nie da się upuszczać plików na okno");
        }
    })
}

fn sluchaj(okno: &ICoreWebView2Controller, app: AppHandle) -> Result<()> {
    let odbior = WebMessageReceivedEventHandler::create(Box::new(move |_, w| {
        if let Some((osoba, pliki)) = w.as_ref().and_then(odczytaj) {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let w = match pliki {
                    Some(p) => app.state::<Program>().silnik.wybrano_pliki(osoba, p).await,
                    None => Wynik { blad: Some(BEZ_MIEJSCA.into()), ..Wynik::default() },
                };
                oddaj(&app, w);
            });
        }
        Ok(())
    }));
    let mut znak = 0;
    unsafe { okno.CoreWebView2()?.add_WebMessageReceived(&odbior, &mut znak) }
}

/// Na kogo spadły i gdzie leżą. Tą samą drogą mogą iść polecenia strony, więc obce napisy pomijamy.
fn odczytaj(w: &ICoreWebView2WebMessageReceivedEventArgs) -> Option<(i64, Option<Vec<PathBuf>>)> {
    let mut napis = PWSTR::null();
    unsafe { w.TryGetWebMessageAsString(&mut napis) }.ok()?;
    let osoba = take_pwstr(napis).strip_prefix(UPUSZCZONE)?.parse().ok()?;
    let pliki = sciezki(w).inspect_err(|e| tracing::warn!(blad = %e, "przeglądarka nie podała upuszczonych plików"));
    Some((osoba, pliki.ok().filter(|p| !p.is_empty() && p.iter().all(|p| !p.as_os_str().is_empty()))))
}

fn sciezki(w: &ICoreWebView2WebMessageReceivedEventArgs) -> Result<Vec<PathBuf>> {
    let rzeczy = unsafe { w.cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?.AdditionalObjects()? };
    let mut ile = 0;
    unsafe { rzeczy.Count(&mut ile)? };
    let sciezka = |i| {
        let mut s = PWSTR::null();
        unsafe { rzeczy.GetValueAtIndex(i)?.cast::<ICoreWebView2File>()?.Path(&mut s)? };
        Ok(take_pwstr(s).into())
    };
    (0..ile).map(sciezka).collect()
}
