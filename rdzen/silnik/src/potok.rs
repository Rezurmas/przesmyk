//! Nazwany potok, którym mówią do programu narzędzia i zaczepy Claude Code. Nie ma w nim niczego, co zmienia zgody.

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use anyhow::{Context as _, Result};
use serde::de::DeserializeOwned;
use tokio::{
    io::{AsyncRead, AsyncWrite, BufReader},
    sync::oneshot,
};
use wspolne::{
    okno::Polecenie,
    rura::{self, Odpowiedz, Prosba, narzedzia as n},
};

use crate::{
    Silnik,
    narzedzia::{Co, Uzycie},
    paczki::lezy_w,
    pamiec::nowe_id,
    watek::Zdarzenie,
};

/// Tyle Claude Code ma na potwierdzenie, że przekazał wynik. Potem listy zadzwonią jeszcze raz.
const NA_POTWIERDZENIE: Duration = Duration::from_secs(20);
/// Co tyle sprawdzamy, czy programy otwartych rozmów jeszcze działają.
const CZY_ZYJE: Duration = Duration::from_secs(3);

type Pilnowane = Arc<Mutex<HashSet<String>>>;

/// Otwiera potok i obsługuje go do końca programu. Błąd: potok o tej nazwie już ktoś ma, czyli program już działa.
pub fn uruchom(silnik: Silnik, nazwa: String, wersja: String) -> Result<tokio::task::JoinHandle<()>> {
    let mut s = rura::serwer(&nazwa, true).context("nie mogę otworzyć połączenia dla Claude Code")?;
    let pilnowane = Pilnowane::default();
    Ok(tokio::spawn(async move {
        loop {
            let polaczony = s.connect().await;
            // Następne okienko powstaje, zanim oddamy to, więc klient nigdy nie trafia na brak potoku
            let nastepny = loop {
                match rura::serwer(&nazwa, false) {
                    Ok(s) => break s,
                    Err(e) => {
                        tracing::error!(blad = format!("{e:#}"), "potok dla Claude Code");
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            };
            let klient = std::mem::replace(&mut s, nastepny);
            if polaczony.is_ok() {
                let (silnik, wersja, pilnowane) = (silnik.clone(), wersja.clone(), pilnowane.clone());
                tokio::spawn(async move {
                    if let Err(e) = rozmawiaj(silnik, klient, &wersja, &pilnowane).await {
                        tracing::debug!(blad = %e, "koniec połączenia z Claude Code");
                    }
                });
            }
        }
    }))
}

/// Zamknięte okno terminala nie uruchamia zaczepu końca rozmowy, więc patrzymy sami.
async fn pilnuj(silnik: Silnik, proces: String, pilnowane: Pilnowane) {
    while rura::zyje(&proces) {
        tokio::time::sleep(CZY_ZYJE).await;
    }
    pilnowane.lock().unwrap_or_else(PoisonError::into_inner).remove(&proces);
    silnik.zdarzenie(Zdarzenie::ProcesZniknal(proces));
}

async fn rozmawiaj(silnik: Silnik, s: impl AsyncRead + AsyncWrite, wersja: &str, pilnowane: &Pilnowane) -> std::io::Result<()> {
    let (r, mut w) = tokio::io::split(s);
    let mut r = BufReader::new(r);
    while let Some(p) = rura::czytaj_linie::<Prosba>(&mut r).await? {
        match p {
            Prosba::Kim => rura::pisz_linie(&mut w, &Odpowiedz::Kim { wersja: wersja.to_owned() }).await?,
            Prosba::PokazOkno => {
                silnik.zdarzenie(Zdarzenie::PokazOkno);
                rura::pisz_linie(&mut w, &Odpowiedz::Dobrze { dopisz: None }).await?;
            }
            Prosba::Zakoncz => {
                silnik.polecenie(Polecenie::Zakoncz).await;
                rura::pisz_linie(&mut w, &Odpowiedz::Dobrze { dopisz: None }).await?;
            }
            Prosba::Rozmowa(x) => {
                if let Some(p) = &x.proces
                    && pilnowane.lock().unwrap_or_else(PoisonError::into_inner).insert(p.clone())
                {
                    tokio::spawn(pilnuj(silnik.clone(), p.clone(), pilnowane.clone()));
                }
                let (tx, rx) = oneshot::channel();
                silnik.zdarzenie(Zdarzenie::Rozmowa { r: x, odp: tx });
                let o = rx.await.unwrap_or(Odpowiedz::Dobrze { dopisz: None });
                rura::pisz_linie(&mut w, &o).await?;
            }
            Prosba::Narzedzie { sesja, proces, folder, nazwa, argumenty } => {
                let u = Uzycie { sesja, proces, co: co(&nazwa, argumenty, folder).await };
                let id = nowe_id();
                let (tx, mut rx) = oneshot::channel();
                silnik.zdarzenie(Zdarzenie::Narzedzie { id, u, odp: tx });
                // Claude Code nic nie pisze, dopóki czeka. Każdy znak albo koniec znaczy, że przestał czekać.
                let o = tokio::select! {
                    biased;
                    o = &mut rx => o.unwrap_or_else(|_| Odpowiedz::Blad { opis: "Przesmyk właśnie się zamyka.".into() }),
                    _ = rura::czytaj_linie::<Prosba>(&mut r) => {
                        silnik.zdarzenie(Zdarzenie::Porzucone { id });
                        return Ok(());
                    }
                };
                let potwierdzil = rura::pisz_linie(&mut w, &o).await.is_ok()
                    && matches!(
                        tokio::time::timeout(NA_POTWIERDZENIE, rura::czytaj_linie::<Prosba>(&mut r)).await,
                        Ok(Ok(Some(Prosba::Odebrane)))
                    );
                if !potwierdzil {
                    silnik.zdarzenie(Zdarzenie::Porzucone { id });
                    return Ok(());
                }
                silnik.zdarzenie(Zdarzenie::Odebrane { id });
            }
            Prosba::Odebrane => {} // spóźnione, listy już zadzwoniły
        }
    }
    Ok(())
}

/// Rozpoznaje narzędzie, sprawdza argumenty i rozwija ścieżki. Dysk bywa wolny, dlatego poza wątkiem silnika.
async fn co(nazwa: &str, argumenty: serde_json::Value, folder: String) -> Co {
    fn arg<T: DeserializeOwned>(v: serde_json::Value) -> Result<T, Co> {
        // Narzędzie bez argumentów dostaje czasem `null` zamiast pustego obiektu
        let v = if v.is_null() { serde_json::json!({}) } else { v };
        serde_json::from_value(v).map_err(|e| Co::Zle(format!("Złe argumenty narzędzia: {e}.")))
    }
    let w = match nazwa {
        n::ZNAJOMI => Ok(Co::Znajomi),
        n::STAN => Ok(Co::Stan),
        n::LISTY => arg::<n::Listy>(argumenty).map(|a| Co::Listy { numer: a.numer }),
        n::ODPOWIEDZ => arg::<n::Odpowiedz>(argumenty).map(|a| Co::Odpowiedz { numer: a.numer, tekst: a.tekst }),
        n::ZAPYTAJ => match arg::<n::Zapytaj>(argumenty) {
            Ok(a) => sciezki(folder, a.pliki).await.map(|(pliki, poza)| Co::Zapytaj { komu: a.komu, tekst: a.tekst, pliki, poza }),
            Err(e) => Err(e),
        },
        n::WYSLIJ_PLIK => match arg::<n::WyslijPlik>(argumenty) {
            Ok(a) => sciezki(folder, vec![a.sciezka]).await.map(|(mut p, poza)| Co::WyslijPlik { komu: a.komu, plik: p.remove(0), poza }),
            Err(e) => Err(e),
        },
        inne => Err(Co::Zle(format!("Przesmyk nie ma narzędzia „{inne}”. Uruchom Claude Code jeszcze raz, żeby odświeżyć wtyczkę."))),
    };
    w.unwrap_or_else(|e| e)
}

/// Prawdziwe miejsca plików, po rozwinięciu dowiązań, i czy któryś leży poza folderem rozmowy.
async fn sciezki(folder: String, pliki: Vec<String>) -> Result<(Vec<PathBuf>, bool), Co> {
    let w = tokio::task::spawn_blocking(move || {
        let folder = PathBuf::from(folder);
        let baza = folder.canonicalize().ok().filter(|f| !zbyt_szeroki(f));
        let mut poza = false;
        let mut w = vec![];
        for p in pliki {
            let cel = folder.join(&p);
            let prawdziwy = cel.canonicalize().map_err(|_| Co::Zle(format!("Nie ma takiego pliku ani folderu: {p}.")))?;
            poza |= !baza.as_ref().is_some_and(|b| lezy_w(b, &prawdziwy));
            w.push(prawdziwy);
        }
        Ok((w, poza))
    });
    w.await.unwrap_or_else(|_| Err(Co::Zle("Nie mogę odczytać tych plików.".into())))
}

/// Cały dysk albo cały folder użytkownika to nie projekt. Leży w nim wszystko, więc o każdy plik pytamy.
fn zbyt_szeroki(f: &Path) -> bool {
    f.parent().is_none()
        || std::env::var_os("USERPROFILE").and_then(|d| Path::new(&d).canonicalize().ok()).is_some_and(|dom| lezy_w(f, &dom))
}

#[cfg(test)]
mod testy {
    use wspolne::okno::Wynik;

    use super::*;

    #[tokio::test]
    async fn plik_spoza_folderu_jest_rozpoznany() {
        let d = std::env::temp_dir().join(format!("przesmyk-potok-{}", wspolne::Nr::losowy()));
        std::fs::create_dir_all(d.join("projekt/środek")).unwrap();
        std::fs::write(d.join("projekt/środek/a.txt"), "a").unwrap();
        std::fs::write(d.join("obok.txt"), "b").unwrap();
        let f = d.join("projekt").display().to_string();
        let poza = |p: &str| {
            let (f, p) = (f.clone(), p.to_owned());
            async move { sciezki(f, vec![p]).await.map(|x| x.1).ok() }
        };
        assert_eq!(poza("środek/a.txt").await, Some(false));
        assert_eq!(poza("ŚRODEK\\A.TXT").await, Some(false), "Windows nie odróżnia wielkości liter");
        assert_eq!(poza("../obok.txt").await, Some(true));
        assert_eq!(poza(&d.join("obok.txt").display().to_string()).await, Some(true));
        assert_eq!(poza("nie-ma.txt").await, None);
        assert!(zbyt_szeroki(Path::new(r"C:\")));
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Cała droga przez prawdziwy potok Windows: zaczep, narzędzie, potwierdzenie i klient, który zniknął w trakcie.
    #[tokio::test(flavor = "multi_thread")]
    async fn prawdziwy_potok() {
        let nazwa = format!(r"\\.\pipe\przesmyk-proba-{}", wspolne::Nr::losowy());
        let (tx, mut kolejka) = tokio::sync::mpsc::unbounded_channel();
        let silnik = Silnik(tx);
        let _p = uruchom(silnik.clone(), nazwa.clone(), "1.2.3".into()).unwrap();
        assert!(uruchom(silnik, nazwa.clone(), "x".into()).is_err(), "drugi program na tym samym potoku nie rusza");
        let klient = tokio::task::spawn_blocking(move || {
            let polacz = || rura::Klient::polacz(&nazwa, Duration::from_secs(5)).unwrap();
            let mut k = polacz();
            assert!(matches!(k.zapytaj(&Prosba::Kim).unwrap(), Odpowiedz::Kim { wersja } if wersja == "1.2.3"));
            assert_eq!(k.znak(), rura::znak_procesu(std::process::id()));
            assert!(matches!(k.zapytaj(&Prosba::PokazOkno).unwrap(), Odpowiedz::Dobrze { .. }));
            assert!(matches!(k.zapytaj(&Prosba::Zakoncz).unwrap(), Odpowiedz::Dobrze { .. }));
            let narzedzie = |nazwa: &str| Prosba::Narzedzie {
                sesja: "s".into(),
                proces: None,
                folder: "C:/".into(),
                nazwa: nazwa.into(),
                argumenty: serde_json::json!({}),
            };
            assert!(matches!(k.zapytaj(&narzedzie(n::STAN)).unwrap(), Odpowiedz::Wynik { tekst, .. } if tekst == "stan"));
            k.wyslij(&Prosba::Odebrane).unwrap();
            // Druga rozmowa w tym samym czasie, zerwana w trakcie czekania
            let mut drugi = polacz();
            drugi.wyslij(&narzedzie(n::ZNAJOMI)).unwrap();
            std::thread::sleep(Duration::from_millis(200));
        });
        let mut kroki = vec![];
        let mut trzymane = vec![];
        while kroki.len() < 6 {
            let z = tokio::time::timeout(Duration::from_secs(8), kolejka.recv()).await.expect("cisza na potoku").unwrap();
            kroki.push(match z {
                Zdarzenie::PokazOkno => "okno",
                Zdarzenie::Polecenie { p: Polecenie::Zakoncz, odp } => {
                    odp.send(Wynik::default()).unwrap();
                    "koniec"
                }
                Zdarzenie::Narzedzie { u, odp, .. } if matches!(u.co, Co::Stan) => {
                    odp.send(Odpowiedz::Wynik { tekst: "stan".into(), blad: false }).unwrap();
                    "narzędzie"
                }
                Zdarzenie::Narzedzie { odp, .. } => {
                    trzymane.push(odp); // silnik jeszcze nie ma odpowiedzi
                    "czeka"
                }
                Zdarzenie::Odebrane { .. } => "odebrane",
                Zdarzenie::Porzucone { .. } => "porzucone",
                _ => "inne",
            });
        }
        klient.await.unwrap();
        assert_eq!(kroki, ["okno", "koniec", "narzędzie", "odebrane", "czeka", "porzucone"]);
    }

    #[tokio::test]
    async fn zle_argumenty_daja_zdanie() {
        assert!(matches!(co(n::LISTY, serde_json::Value::Null, String::new()).await, Co::Listy { numer: None }));
        assert!(matches!(co(n::ODPOWIEDZ, serde_json::json!({"numer": "1"}), String::new()).await, Co::Zle(_)));
        assert!(matches!(co("przesmyk_ustaw_tryb", serde_json::json!({}), String::new()).await, Co::Zle(_)));
    }
}
