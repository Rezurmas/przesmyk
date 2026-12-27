//! Nazwany potok, którym mówią do programu narzędzia i zaczepy Claude Code. Nie ma w nim niczego, co zmienia zgody.

use std::{
    collections::HashSet,
    path::{Component, Path, PathBuf, Prefix},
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
        let prawdziwy = folder.canonicalize().ok();
        // Litera dysku bywa udziałem sieciowym, więc liczy się też prawdziwe miejsce folderu
        let mut udzialy = vec![udzial(&folder), prawdziwy.as_deref().and_then(udzial)];
        za_dowiazaniami(&folder, dowiazanie, |p| {
            udzialy.push(udzial(p));
            true
        });
        let znany = |p: &Path| udzial(p).is_some_and(|u| udzialy.contains(&Some(u)));
        let baza = prawdziwy.filter(|f| !zbyt_szeroki(f));
        let mut poza = false;
        let mut w = vec![];
        for p in pliki {
            let cel = folder.join(&p);
            // Samo zajrzenie pod adres w sieci pokazuje obcemu serwerowi, kim jest właściciel, więc odmowa pada wcześniej
            if !(na_dysku(&cel) || znany(&cel)) || !za_dowiazaniami(&cel, dowiazanie, |p| na_dysku(p) || znany(p) || wolumin(p)) {
                return Err(Co::Zle(format!(
                    "Przesmyk nie otwiera ścieżek sieciowych ani urządzeń, także przez dowiązanie: {p}. Plik musi leżeć na dysku tego komputera albo w folderze tej rozmowy."
                )));
            }
            let prawdziwy = cel.canonicalize().map_err(|_| Co::Zle(format!("Nie ma takiego pliku ani folderu: {p}.")))?;
            poza |= !baza.as_ref().is_some_and(|b| lezy_w(b, &prawdziwy));
            w.push(prawdziwy);
        }
        Ok((w, poza))
    });
    w.await.unwrap_or_else(|_| Err(Co::Zle("Nie mogę odczytać tych plików.".into())))
}

fn przedrostek(p: &Path) -> Option<Prefix<'_>> {
    match p.components().next() {
        Some(Component::Prefix(x)) => Some(x.kind()),
        _ => None,
    }
}

fn na_dysku(p: &Path) -> bool {
    matches!(przedrostek(p), Some(Prefix::Disk(_) | Prefix::VerbatimDisk(_)))
}

/// Dysk podpięty jako folder. Tak zapisuje go Windows w dowiązaniu.
fn wolumin(p: &Path) -> bool {
    matches!(przedrostek(p), Some(Prefix::Verbatim(n)) if n.to_string_lossy().to_lowercase().starts_with("volume{"))
}

/// Cel dowiązania albo złącza. Zwykły plik, folder i plik z OneDrive celu nie mają.
fn dowiazanie(p: &Path) -> Option<PathBuf> {
    std::fs::read_link(p).ok()
}

/// Idzie po ścieżce człon po członie i pyta o każdy cel, zanim cokolwiek pod nim otworzy. Fałsz: na któryś nie ma zgody.
fn za_dowiazaniami(p: &Path, czytaj: impl Fn(&Path) -> Option<PathBuf>, mut wolno: impl FnMut(&Path) -> bool) -> bool {
    let bez_kropek = |p: PathBuf| std::path::absolute(&p).unwrap_or(p);
    let mut p = bez_kropek(p.into());
    // Windows przechodzi najwyżej 63 dowiązania, więc dłuższej drogi i tak nikt nie otworzy
    for _ in 0..64 {
        let (mut tu, mut dalej) = (PathBuf::new(), p.components());
        let cel = loop {
            let Some(c) = dalej.next() else { return true };
            tu.push(c);
            if matches!(c, Component::Normal(_))
                && let Some(cel) = czytaj(&tu)
            {
                tu.pop();
                break tu.join(cel);
            }
        };
        if !wolno(&cel) {
            return false;
        }
        p = bez_kropek(cel.join(dalej.as_path()));
    }
    true
}

/// Serwer i udział z samego zapisu ścieżki sieciowej, małymi literami.
fn udzial(p: &Path) -> Option<(String, String)> {
    match przedrostek(p)? {
        Prefix::UNC(s, u) | Prefix::VerbatimUNC(s, u) => Some((s.to_string_lossy().to_lowercase(), u.to_string_lossy().to_lowercase())),
        _ => None,
    }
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

    /// Samo otwarcie takiej ścieżki pokazałoby obcemu serwerowi nazwę konta, więc odmowa musi paść przed dotknięciem dysku.
    #[tokio::test]
    async fn sciezki_sieciowe_i_urzadzen_odpadaja_po_zapisie() {
        let odmowa = |f: &str, p: &str| {
            let (f, p) = (f.to_owned(), p.to_owned());
            async move {
                match sciezki(f, vec![p]).await {
                    Err(Co::Zle(t)) => t,
                    _ => String::new(),
                }
            }
        };
        let d = std::env::temp_dir().display().to_string();
        for p in [
            r"\\127.0.0.1\nie-ma\a.txt",
            "//127.0.0.1/nie-ma/a.txt",
            r"\/127.0.0.1/nie-ma\a.txt",
            r"\\?\UNC\127.0.0.1\nie-ma\a.txt",
            "//?/UNC/127.0.0.1/nie-ma/a.txt",
            r"\\.\UNC\127.0.0.1\nie-ma\a.txt",
            r"\\?\GLOBALROOT\Device\nie-ma",
            r"\\.\pipe\przesmyk-nie-ma",
        ] {
            assert!(odmowa(&d, p).await.contains("sieciow"), "{p}");
        }
        assert!(odmowa("", r"\??\UNC\127.0.0.1\nie-ma\a.txt").await.contains("sieciow"), "bez folderu rozmowy ta ścieżka też wychodzi do sieci");
        let udzial = r"\\127.0.0.1\nie-ma\projekt";
        for p in ["a.txt", r"\\127.0.0.1\NIE-MA\a.txt", r"\\?\UNC\127.0.0.1\nie-ma\a.txt"] {
            assert!(odmowa(udzial, p).await.contains("Nie ma takiego"), "projekt leży na tym udziale: {p}");
        }
        assert!(odmowa(udzial, r"\\127.0.0.1\inny\a.txt").await.contains("sieciow"));
        let ja = std::env::current_exe().unwrap().canonicalize().unwrap().display().to_string();
        assert!(ja.starts_with(r"\\?\") && sciezki(d, vec![ja]).await.is_ok());
    }

    /// Dowiązania symbolicznego nie założy się tu bez uprawnień, więc cele są zmyślone. Złącze jest prawdziwe.
    #[tokio::test]
    async fn dowiazanie_do_sieci_odpada_przed_otwarciem() {
        let cele = [
            (r"C:\p\siec", r"\\obcy\u"),
            (r"C:\p\urzadzenie", r"\\.\pipe\x"),
            (r"C:\p\lancuch", r"..\q\dalej"),
            (r"C:\q\dalej", r"D:\siec"),
            (r"D:\siec", r"\\?\UNC\obcy\u"),
            (r"C:\p\swoj", r"\\nasz\projekt\a"),
            (r"\\nasz\projekt\a\wyjscie", r"\\obcy\u"),
            (r"C:\p\zwykle", r"D:\dane"),
            (r"C:\p\od-korzenia", r"\q"),
            (r"C:\p\dysk", r"\\?\Volume{0a}\"),
            (r"C:\p\petla", "petla"),
        ];
        let otwarte = Mutex::new(vec![]);
        let wolno = |p: &str| {
            let czytaj = |p: &Path| {
                otwarte.lock().unwrap().push(p.to_owned());
                cele.iter().find(|(skad, _)| Path::new(skad) == p).map(|(_, cel)| cel.into())
            };
            let nasz = |p: &Path| udzial(p).is_some_and(|u| u == ("nasz".into(), "projekt".into()));
            za_dowiazaniami(Path::new(p), czytaj, |p| na_dysku(p) || nasz(p) || wolumin(p))
        };
        for p in [r"siec", r"siec\a.txt", r"SIEC\..\siec", r"urzadzenie", r"lancuch\a.txt", r"swoj\wyjscie\a.txt", r"od-korzenia\dalej\a.txt"] {
            assert!(!wolno(&format!(r"C:\p\{p}")), "{p}");
        }
        assert!(otwarte.lock().unwrap().iter().all(|p| udzial(p).is_none_or(|u| u.0 == "nasz")), "sprawdzanie samo weszło w sieć");
        for p in [r"a.txt", r"siec\..\a.txt", r"swoj\a.txt", r"zwykle\a.txt", r"od-korzenia\a.txt", r"dysk\a.txt", r"petla"] {
            assert!(wolno(&format!(r"C:\p\{p}")), "{p}");
        }

        let d = std::env::temp_dir().join(format!("przesmyk-potok-{}", wspolne::Nr::losowy()));
        std::fs::create_dir_all(d.join("projekt/w środku")).unwrap();
        std::fs::create_dir_all(d.join("obok")).unwrap();
        for f in ["projekt/w środku/a.txt", "obok/b.txt"] {
            std::fs::write(d.join(f), "a").unwrap();
        }
        let w = |p: &str| d.join(p.replace('/', "\\"));
        let zlacze = |z: &str, cel: &Path| std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(w(z)).arg(cel).output().unwrap().status.success();
        for (z, cel) in [("projekt/blisko", "projekt/w środku"), ("projekt/daleko", "obok"), ("skrot", "projekt")] {
            assert!(zlacze(z, &w(cel)));
            assert_eq!(dowiazanie(&w(z)).as_deref(), Some(&*w(cel)));
        }
        for f in ["projekt", "skrot"] {
            let poza = async |p: &str| sciezki(d.join(f).display().to_string(), vec![p.to_owned()]).await.map(|x| x.1).ok();
            assert_eq!((poza("blisko/a.txt").await, poza("daleko/b.txt").await), (Some(false), Some(true)), "{f}");
        }
        // Jedyny cel spoza zwykłych dysków, na jaki Windows zakłada złącze każdemu
        let urzadzenie = |n: i32| zlacze("projekt/urzadzenie", Path::new(&format!(r"\\?\GLOBALROOT\Device\HarddiskVolume{n}\nie-ma")));
        assert!((1..=30).any(urzadzenie));
        let Err(Co::Zle(t)) = sciezki(w("projekt").display().to_string(), vec!["urzadzenie/a.txt".into()]).await else { panic!() };
        assert!(t.contains("sieciow"), "{t}");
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
