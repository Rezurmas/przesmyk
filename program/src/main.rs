//! Program, który widzi właściciel: okno, ikona przy zegarze i cała reszta pod spodem.
#![windows_subsystem = "windows"]

mod ikony;
mod instalacja;
mod okno;
mod przejscie;
mod system;
mod upuszczanie;
mod zegar;

use std::{
    io::ErrorKind,
    path::Path,
    sync::Arc,
    time::{Duration, SystemTime},
};

use anyhow::{Context, Result, bail, ensure};
use calosc::{Calosc, Ustawienia};
use silnik::{Czasy, DoSystemu, Silnik, Wyjscia};
use spotkanie::KatalogPkarr;
use tauri::{AppHandle, Emitter, Manager, RunEvent, WindowEvent};
use tokio::sync::{mpsc, watch};
use tracing_appender::rolling::{RollingFileAppender, Rotation};
use windows_sys::Win32::Foundation::ERROR_PIPE_BUSY;
use wspolne::{
    okno::{StanOkna, Wynik},
    profil::Profil,
    rura::{Klient, Prosba},
};

fn main() {
    let argumenty: Vec<String> = std::env::args().skip(1).collect();
    if let Some(kod) = instalacja::na_prosbe(&argumenty) {
        std::process::exit(kod);
    }
    if let Err(e) = uruchom() {
        tracing::error!(blad = format!("{e:#}"), "program się nie uruchomił");
        system::powiedz(&format!("Przesmyk się nie uruchomił.\n\n{e:#}"));
        std::process::exit(1);
    }
}

fn uruchom() -> Result<()> {
    let profil = Profil::z_otoczenia()?;
    let cicho = std::env::args().any(|a| a == system::CICHO);
    if juz_dziala(&profil, cicho, false)? {
        return Ok(());
    }
    dziennik(&profil.folder_dziennika())?;
    // Windows 11 ma go od początku, ale programy, które „odchudzają” system, potrafią go usunąć
    ensure!(
        tauri::webview_version().is_ok(),
        "W tym Windows brakuje składnika WebView2, który rysuje okna. Pobierz „WebView2 Runtime” ze strony Microsoft i uruchom Przesmyk jeszcze raz."
    );
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    tauri::async_runtime::set(rt.handle().clone());
    let ustawienia = Ustawienia {
        profil: profil.clone(),
        wersja: env!("CARGO_PKG_VERSION").into(),
        przekazniki: siec::Przekazniki::publiczne(),
        katalog: Arc::new(KatalogPkarr::publiczne()?),
        mcp: instalacja::mcp()?,
        claude: None,
        zmienne: vec![],
        czasy: Czasy::default(),
    };
    let (calosc, wyjscia) = match rt.block_on(calosc::uruchom(ustawienia)) {
        Ok(x) => x,
        // Dwa kliknięcia w ikonę naraz: ten drugi zdążył wystartować między sprawdzeniem a startem
        Err(_) if juz_dziala(&profil, cicho, true)? => return Ok(()),
        Err(e) => return Err(e),
    };
    tracing::info!(wersja = env!("CARGO_PKG_VERSION"), "start");
    instalacja::po_starcie(&profil.nazwa, wyjscia.stan.borrow().autostart);

    let program = okno::Program { silnik: calosc.silnik.clone(), stan: wyjscia.stan.clone() };
    let app = tauri::Builder::default()
        .manage(program)
        .manage(przejscie::Miejsce::default())
        .invoke_handler(tauri::generate_handler![okno::stan, okno::polecenie, okno::podpowiedz, przejscie::pasek, przejscie::kartka, przejscie::z_karty])
        .on_window_event(|w, e| {
            // Zamknięcie okna tylko je chowa. Program kończy się z menu ikony przy zegarze.
            if let WindowEvent::CloseRequested { api, .. } = e {
                api.prevent_close();
                if w.label() == okno::GLOWNE {
                    let _ = w.hide();
                }
            }
        })
        .setup(move |app| {
            let app = app.handle();
            let ikona = zegar::postaw(app, &calosc.silnik)?;
            let glowne = okno::utworz(app, &profil)?;
            // Bez przejścia listy dochodzą tak samo, tylko ich nie widać przy brzegu ekranu
            if let Err(e) = przejscie::utworz(app, &profil) {
                tracing::warn!(blad = %e, "nie ma okna przejścia");
            }
            // Na końcu, bo tworzenie pozostałych okien zatrzymuje na chwilę to, które już widać
            if !cicho {
                okno::pokaz(&glowne);
            }
            podlacz(app, calosc, wyjscia, ikona, profil.nazwa.clone());
            Ok(())
        })
        .build(tauri::generate_context!())
        .context("okno się nie uruchomiło")?;
    app.run(|_, e| {
        if let RunEvent::ExitRequested { api, code: None, .. } = e {
            api.prevent_exit();
        }
    });
    Ok(())
}

/// Gdy program już działa na tym koncie, ma tylko pokazać okno. Cichy start nie pokazuje niczego.
/// Błąd: nazwę potoku trzyma ktoś obcy, więc program i tak by nie ruszył. Zajęte miejsca mówią o tym dopiero `po_probie` startu,
/// bo nasz program zawsze ma następne wolne.
fn juz_dziala(profil: &Profil, cicho: bool, po_probie: bool) -> Result<bool> {
    let prosba = if cicho { Prosba::Kim } else { Prosba::PokazOkno };
    match Klient::polacz(&profil.rura, Duration::from_secs(1)).and_then(|mut k| k.zapytaj(&prosba)) {
        Ok(_) => Ok(true),
        // Konta programu z prawami administratora czasem nie da się odczytać, więc zdanie mówi o obu powodach
        Err(e) if e.kind() == ErrorKind::PermissionDenied || po_probie && e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) => bail!(
            "Miejsce, przez które Przesmyk łączy się z Claude Code, zajął program z innego konta Windows albo uruchomiony jako administrator. \
             Wyloguj inne konto Windows albo zamknij tamten program i uruchom Przesmyk jeszcze raz."
        ),
        Err(_) => Ok(false),
    }
}

/// Pisze tylko nasz kod. Biblioteki sieciowe wpisywałyby do dziennika adresy, więc milczą wszystkie, także te przyszłe.
fn dziennik(folder: &Path) -> Result<()> {
    std::fs::create_dir_all(folder).context("nie mogę pisać do folderu programu")?;
    let plik = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix("przesmyk")
        .filename_suffix("log")
        .max_log_files(7)
        .build(folder)
        .context("nie mogę pisać do folderu programu")?;
    let nasze = ["przesmyk", "baza", "calosc", "klod", "pliki", "siec", "silnik", "spotkanie", "wspolne"];
    let filtr = nasze.iter().fold("off".to_owned(), |f, n| f + "," + n + "=info");
    tracing_subscriber::fmt().with_env_filter(filtr).with_ansi(false).with_writer(plik).init();
    Ok(())
}

fn podlacz(app: &AppHandle, calosc: Calosc, w: Wyjscia, ikona: zegar::Ikona, profil: String) {
    let Wyjscia { stan, ruch, system } = w;
    tauri::async_runtime::spawn(pokazuj_stan(app.clone(), stan, ikona));
    tauri::async_runtime::spawn(przejscie::prowadz(app.clone(), ruch));
    tauri::async_runtime::spawn(pilnuj_uspienia(calosc.silnik.clone()));
    tauri::async_runtime::spawn(sluchaj_silnika(app.clone(), calosc, system, profil));
}

async fn pokazuj_stan(app: AppHandle, mut stan: watch::Receiver<Arc<StanOkna>>, mut ikona: zegar::Ikona) {
    loop {
        let s = stan.borrow_and_update().clone();
        ikona.odswiez(&s);
        let _ = app.emit_to(okno::GLOWNE, "stan", &*s);
        if stan.changed().await.is_err() {
            return;
        }
    }
}

/// Podczas snu komputera zegary programu stoją, więc długa przerwa między dwoma krótkimi krokami to właśnie sen.
async fn pilnuj_uspienia(silnik: Silnik) {
    let krok = Duration::from_secs(5);
    let mut ostatnio = SystemTime::now();
    loop {
        tokio::time::sleep(krok).await;
        let teraz = SystemTime::now();
        if teraz.duration_since(ostatnio).is_ok_and(|d| d > krok * 4) {
            tracing::info!("komputer się obudził");
            silnik.obudzony();
        }
        ostatnio = teraz;
    }
}

async fn sluchaj_silnika(app: AppHandle, calosc: Calosc, mut system: mpsc::UnboundedReceiver<DoSystemu>, profil: String) {
    while let Some(co) = system.recv().await {
        let Some(glowne) = app.get_webview_window(okno::GLOWNE) else { continue };
        let silnik = calosc.silnik.clone();
        match co {
            DoSystemu::Zakoncz => break,
            DoSystemu::UkryjOkno => {
                let _ = glowne.hide();
            }
            DoSystemu::PokazOkno { sprawa, odpisz } => {
                okno::pokaz(&glowne);
                let _ = glowne.emit_to(okno::GLOWNE, "pokaz", okno::Pokaz { sprawa, odpisz });
            }
            DoSystemu::Kopiuj(tekst) => oddaj(&app, blad(system::kopiuj(tekst), "Nie udało się skopiować. Spróbuj jeszcze raz.")),
            DoSystemu::PokazFolder(f) => {
                let app = app.clone();
                tauri::async_runtime::spawn_blocking(move || oddaj(&app, blad(system::pokaz_folder(&f), "Windows nie otworzył tego folderu.")));
            }
            DoSystemu::Autostart(tak) => oddaj(&app, blad(system::autostart(&profil, tak), "Windows nie zapisał tego ustawienia.")),
            // Okno wyboru może stać otwarte godzinami, więc nie zatrzymuje pozostałych poleceń
            DoSystemu::WybierzFolder { osoba } => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let f = tauri::async_runtime::spawn_blocking(move || system::wybierz_folder(&glowne, "Folder dla Claude'a")).await;
                    if let Ok(Some(f)) = f {
                        oddaj(&app, silnik.wybrano_folder(osoba, f).await);
                    }
                });
            }
            DoSystemu::WybierzPliki { osoba, folder } => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    let p = tauri::async_runtime::spawn_blocking(move || {
                        if folder {
                            system::wybierz_folder(&glowne, "Folder do wysłania").into_iter().collect()
                        } else {
                            system::wybierz_pliki(&glowne, "Pliki do wysłania")
                        }
                    });
                    if let Ok(p) = p.await
                        && !p.is_empty()
                    {
                        oddaj(&app, silnik.wybrano_pliki(osoba, p).await);
                    }
                });
            }
        }
    }
    for o in app.webview_windows().into_values() {
        let _ = o.hide();
    }
    zegar::schowaj(&app);
    if tokio::time::timeout(Duration::from_secs(5), calosc.zamknij()).await.is_err() {
        tracing::warn!("nie wszystko zdążyło się zamknąć");
    }
    tracing::info!("koniec");
    app.exit(0);
}

fn blad(r: Result<()>, tekst: &str) -> Wynik {
    match r {
        Ok(()) => Wynik::default(),
        Err(e) => {
            tracing::warn!(blad = format!("{e:#}"), "polecenie dla Windows się nie udało");
            Wynik { blad: Some(tekst.into()), ..Wynik::default() }
        }
    }
}

/// Odpowiedź na coś, co skończyło się dopiero po kliknięciu, na przykład wybór folderu.
pub(crate) fn oddaj(app: &AppHandle, w: Wynik) {
    if w.info.is_some() || w.blad.is_some() {
        let _ = app.emit_to(okno::GLOWNE, "wynik", w);
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use tokio::{io::BufReader, net::windows::named_pipe::ServerOptions};
    use wspolne::{Nr, rura};

    fn profil() -> Profil {
        Profil::nowy("proba", Some(&std::env::temp_dir().join(format!("przesmyk-start-{}", Nr::losowy())))).unwrap()
    }

    fn cudzy(p: &Profil, cicho: bool, po_probie: bool) {
        let e = juz_dziala(p, cicho, po_probie).unwrap_err().to_string();
        assert!(e.contains("innego konta Windows") && !e.contains("już działa"), "{e}");
    }

    /// Potok, który tylko nadaje, odmawia otwarcia do zapisu tak samo jak potok zamknięty przed innym kontem.
    #[tokio::test]
    async fn cudzy_potok_to_nie_nasz_program() {
        let p = profil();
        assert!(!juz_dziala(&p, true, false).unwrap(), "nikt nie trzyma potoku");
        let _obcy = ServerOptions::new().first_pipe_instance(true).access_inbound(false).create(&p.rura).unwrap();
        for cicho in [true, false] {
            cudzy(&p, cicho, false);
        }
    }

    /// Przed startem to może być chwilowy tłok, a po nieudanym starcie już nie.
    #[tokio::test]
    async fn cudzy_potok_bez_wolnego_miejsca() {
        let p = profil();
        let _obcy = ServerOptions::new().first_pipe_instance(true).max_instances(1).create(&p.rura).unwrap();
        let _polaczony = std::fs::OpenOptions::new().read(true).write(true).open(&p.rura).unwrap();
        assert!(!juz_dziala(&p, true, false).unwrap());
        assert!(rura::serwer(&p.rura, true).is_err(), "program nie ruszy");
        cudzy(&p, true, true);
    }

    /// Drugie kliknięcie w ikonę trafia na nasz program, także gdy ten wystartował chwilę wcześniej.
    #[tokio::test]
    async fn nasz_program_juz_dziala() {
        for po_probie in [false, true] {
            let p = profil();
            let mut s = rura::serwer(&p.rura, true).unwrap();
            let klient = tokio::task::spawn_blocking(move || juz_dziala(&p, true, po_probie));
            s.connect().await.unwrap();
            assert_eq!(rura::czytaj_linie(&mut BufReader::new(&mut s)).await.unwrap(), Some(Prosba::Kim));
            rura::pisz_linie(&mut s, &rura::Odpowiedz::Kim { wersja: "1".into() }).await.unwrap();
            assert!(klient.await.unwrap().unwrap());
        }
    }
}
