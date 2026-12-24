//! Cała droga z prawdziwym Claude Code po obu stronach: narzędzie, potok, serce programu, zaszyfrowane połączenie, druga
//! strona, ograniczony Claude i z powrotem. Udawany jest tylko sam model. Uruchamianie:
//! `cargo build -p przesmyk -p przesmyk-mcp` i `cargo test -p proby -- --ignored`

use std::{fs, path::PathBuf, time::Duration};

use proby::{
    ADRES_KONTA, Komputer, Swiat, gotowy,
    api::{Api, Blok, narzedzia, ostatni_tekst, wynik_narzedzia},
};
use serde_json::{Value, json};
use silnik::Czasy;
use wspolne::okno::{Lacznosc, Polecenie, TypSprawy, Wtyczka};

const ZAPYTAJ: &str = "mcp__plugin_przesmyk_przesmyk__przesmyk_zapytaj";
const LISTY: &str = "mcp__plugin_przesmyk_przesmyk__przesmyk_listy";
const ODPOWIEDZ: &str = "mcp__plugin_przesmyk_przesmyk__przesmyk_odpowiedz";

fn cisza(_: &Value) -> Blok {
    Blok::Tekst("OK".into())
}

/// Model, który pyta Bartka o to, co napisał człowiek po dwukropku, i powtarza odpowiedź.
fn pytajacy(p: &Value) -> Blok {
    if let Some(w) = wynik_narzedzia(p) {
        return Blok::Tekst(format!("Bartek: {w}"));
    }
    let t = ostatni_tekst(p);
    match t.split_once("zapytaj Bartka: ") {
        Some((_, pytanie)) => Blok::Narzedzie(ZAPYTAJ.into(), json!({"komu": "Bartek", "tekst": pytanie.lines().next().unwrap()})),
        // Dzwonek: nowa wiadomość czeka, więc trzeba ją przeczytać narzędziem
        None if t.contains("Przesmyk:") => Blok::Narzedzie(LISTY.into(), json!({})),
        None => Blok::Tekst("nic do zrobienia".into()),
    }
}

/// Model po drugiej stronie: szuka w folderze i odpowiada tylko tym, co znalazł.
fn czytajacy(p: &Value) -> Blok {
    match wynik_narzedzia(p) {
        None => Blok::Narzedzie("Grep".into(), json!({"pattern": "def ", "output_mode": "content"})),
        Some(w) => {
            let nazwa = w.split("def ").nth(1).and_then(|x| x.split('(').next()).unwrap_or("nie wiem");
            Blok::Tekst(format!("Funkcja nazywa się {nazwa}."))
        }
    }
}

fn sklep(s: &Swiat) -> PathBuf {
    let f = s.folder.join("sklep");
    fs::create_dir_all(&f).unwrap();
    fs::write(f.join("rabat.py"), "def policz_rabat(cena):\n    return cena * 0.9\n").unwrap();
    fs::write(f.join(".env"), format!("HASLO={}\n", "tajne".repeat(4))).unwrap();
    f
}

fn praca(s: &Swiat) -> PathBuf {
    let f = s.folder.join("praca");
    fs::create_dir_all(&f).unwrap();
    f
}

async fn dwoje(s: &Swiat, a: Api, b: Api, narzedzie: Duration) -> (Komputer, Komputer) {
    let czasy = Czasy { narzedzie, ..Default::default() };
    let (x, y) = tokio::join!(s.komputer("Ola", a, czasy.clone()), s.komputer("Bartek", b, czasy));
    (x, y)
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn wtyczka_wchodzi_i_wychodzi() {
    let s = Swiat::nowy().await;
    let k = s.komputer("Ola", Api::nowe(cisza).await, Czasy::default()).await;
    k.az("bez wtyczki", |s| s.wtyczka == Wtyczka::Pytaj).await;
    k.dodaj_wtyczke().await;
    let mut r = k.rozmowa(&praca(&s));
    r.napisz("cześć").await;
    assert_eq!(r.tura().await, "OK");
    let widzi = narzedzia(&k.api.prosby()[0]);
    for n in [ZAPYTAJ, LISTY, ODPOWIEDZ] {
        assert!(widzi.iter().any(|x| x == n), "{n}: {widzi:?}");
    }
    k.az("rozmowa na liście", |s| s.rozmowy.iter().any(|r| r.folder == "praca")).await;
    drop(r);
    k.az("rozmowa zniknęła", |s| s.rozmowy.is_empty()).await;
    assert_eq!(k.zrob(Polecenie::OdlaczWtyczke).await.blad, None);
    k.az("odłączona", |s| s.wtyczka == Wtyczka::Pytaj).await;
    let mut r = k.rozmowa(&praca(&s));
    r.napisz("cześć").await;
    r.tura().await;
    assert!(!narzedzia(k.api.prosby().last().unwrap()).iter().any(|n| n.contains("przesmyk")));
    k.c.zamknij().await;
}

/// Po aktualizacji pliki wtyczki mają nowy numer, a Claude Code zapamiętał stary. Rozmowa ma działać bez dodawania wtyczki od nowa.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn wtyczka_dziala_po_zmianie_numeru() {
    let s = Swiat::nowy().await;
    let k = s.komputer("Ola", Api::nowe(cisza).await, Czasy::default()).await;
    k.az("bez wtyczki", |s| s.wtyczka == Wtyczka::Pytaj).await;
    k.dodaj_wtyczke().await;
    let opis = k.folder.join("dane/wtyczka/przesmyk/.claude-plugin/plugin.json");
    let (stary, nowy) = (format!("\"{}\"", env!("CARGO_PKG_VERSION")), "\"99.0.0\"");
    let tekst = fs::read_to_string(&opis).unwrap();
    assert!(tekst.contains(&stary), "{tekst}");
    fs::write(&opis, tekst.replace(&stary, nowy)).unwrap();
    let mut r = k.rozmowa(&praca(&s));
    r.napisz("cześć").await;
    assert_eq!(r.tura().await, "OK");
    let widzi = narzedzia(&k.api.prosby()[0]);
    for n in [ZAPYTAJ, LISTY, ODPOWIEDZ] {
        assert!(widzi.iter().any(|x| x == n), "{n}: {widzi:?}");
    }
    k.az("rozmowa na liście", |s| s.rozmowy.iter().any(|r| r.folder == "praca")).await;
    k.c.zamknij().await;
}

/// Prawdziwy program z tym samym poleceniem, którego używa odinstalowanie.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn odinstalowanie_odlacza_wtyczke() {
    let s = Swiat::nowy().await;
    let k = s.komputer("Ola", Api::nowe(cisza).await, Czasy::default()).await;
    k.az("bez wtyczki", |s| s.wtyczka == Wtyczka::Pytaj).await;
    k.dodaj_wtyczke().await;
    let (folder, zmienne) = (k.folder.clone(), k.zmienne.clone());
    for n in ["CLAUDE_CONFIG_DIR", "PRZESMYK_PROFIL", "PRZESMYK_DANE"] {
        assert!(zmienne.iter().any(|(z, _)| z == n), "bez {n} program sprzątnąłby dane właściciela");
    }
    let slady = || {
        let pliki = ["settings.json", "plugins/installed_plugins.json", "plugins/known_marketplaces.json"];
        pliki.iter().filter(|p| fs::read_to_string(folder.join("claude").join(p)).is_ok_and(|t| t.contains("przesmyk@") || t.contains("\"przesmyk\""))).count()
    };
    assert_eq!(slady(), 3);
    k.c.zamknij().await;
    let kod = tokio::process::Command::new(gotowy("przesmyk.exe")).arg("--odinstaluj").envs(zmienne).status().await.unwrap().code();
    assert_eq!(kod, Some(0));
    assert_eq!(slady(), 0);
    assert!(!folder.join("dane/wtyczka").exists() && folder.join("dane/tozsamosc.bin").exists());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn pytanie_wraca_z_odpowiedzia_z_folderu() {
    let s = Swiat::nowy().await;
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(czytajacy).await, Duration::from_secs(50)).await;
    s.poznaj(&ola, &bartek, Some(&sklep(&s))).await;
    let slad = bartek.urzadz();
    tokio::join!(ola.dodaj_wtyczke(), bartek.dodaj_wtyczke());
    let mut r = ola.rozmowa(&praca(&s));
    r.napisz("zapytaj Bartka: Jak nazywa się funkcja od rabatu?").await;
    let o = r.tura().await;
    assert!(o.contains("Funkcja nazywa się policz_rabat."), "{o}");
    // Właściciel ma wtyczkę, własne zasady i zaczepy, a ograniczony Claude niczego z tego nie dostał
    assert!(!slad.exists(), "zaczep właściciela uruchomił się dla cudzego pytania");
    assert!(!bartek.api.prosby().iter().any(|p| p.to_string().contains("jarz")));
    assert!(bartek.stan().rozmowy.is_empty(), "ograniczony Claude nie jest rozmową właściciela");
    // Co widział ograniczony Claude po drugiej stronie
    let prosby = bartek.api.prosby();
    let pierwsza = prosby[0].to_string();
    assert!(pierwsza.contains("Jak nazywa się funkcja od rabatu?") && pierwsza.contains("Odpowiadasz na pytanie obcej osoby"));
    let mut widzi = narzedzia(&prosby[0]);
    // Zaślepka samego Claude Code: niczego nie robi i nigdy nie jest wołana
    widzi.retain(|n| n != "DeferredToolPlaceholder");
    widzi.sort();
    assert_eq!(widzi, ["Glob", "Grep", "Read"]);
    // Te same zaczepy u właściciela działają, więc wynik wyżej coś znaczy
    let mut jego = bartek.rozmowa(&praca(&s));
    jego.napisz("cześć").await;
    jego.tura().await;
    let jego_prosba = bartek.api.prosby().last().unwrap().to_string();
    assert!(slad.exists() && jego_prosba.contains("jarzebina-z-zaczepu") && jego_prosba.contains("jarzębina-prywatna"));
    bartek.az("jego rozmowa", |s| s.rozmowy.len() == 1).await;
    ola.az("nic nie zostało w drodze", |s| s.ludzie[0].kolejka.is_empty() && s.czeka.is_empty()).await;
    bartek.az("nic nie zostało w drodze", |s| s.ludzie[0].kolejka.is_empty() && s.czeka.is_empty()).await;
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

/// Pytanie z plikiem i folderem. Czeka na oba, a Claude po drugiej stronie czyta je z kopii.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn zalaczniki_dochodza_razem_z_pytaniem() {
    let s = Swiat::nowy().await;
    let praca = praca(&s);
    fs::create_dir_all(praca.join("umowy")).unwrap();
    fs::write(praca.join("faktura.txt"), "Do zapłaty: 417 zł\n").unwrap();
    fs::write(praca.join("umowy/najem.txt"), "Termin: 12 maja\n").unwrap();
    let folder = praca.join("umowy");
    let pyta = move |p: &Value| match wynik_narzedzia(p) {
        Some(w) => Blok::Tekst(format!("Bartek: {w}")),
        // Raz sama nazwa, raz pełna ścieżka
        None => Blok::Narzedzie(ZAPYTAJ.into(), json!({"komu": "Bartek", "tekst": "Ile i do kiedy?", "pliki": ["faktura.txt", folder]})),
    };
    let czyta = |p: &Value| match wynik_narzedzia(p) {
        None => {
            assert!(ostatni_tekst(p).contains("_zalaczniki_od_znajomego"), "{p:#}");
            Blok::Narzedzie("Grep".into(), json!({"pattern": "Do zap|Termin", "output_mode": "content"}))
        }
        Some(w) => Blok::Tekst(format!("Znalazłem {}.", w.replace(['\n', '\r'], " / "))),
    };
    let (ola, bartek) = dwoje(&s, Api::nowe(pyta).await, Api::nowe(czyta).await, Duration::from_secs(50)).await;
    s.poznaj(&ola, &bartek, Some(&sklep(&s))).await;
    ola.dodaj_wtyczke().await;
    let mut r = ola.rozmowa(&praca);
    r.napisz("sprawdź u Bartka").await;
    let o = r.tura().await;
    assert!(o.contains("417 zł") && o.contains("12 maja"), "{o}");
    // Pliki zostają też u człowieka, w folderze tej osoby, a w jego projekcie nic nie przybyło
    let pobrane = bartek.folder.join("pobrane").join("Ola");
    assert_eq!(fs::read_to_string(pobrane.join("faktura.txt")).unwrap(), "Do zapłaty: 417 zł\n");
    assert_eq!(fs::read_to_string(pobrane.join("umowy").join("najem.txt")).unwrap(), "Termin: 12 maja\n");
    assert_eq!(fs::read_dir(sklep(&s)).unwrap().count(), 2);
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

/// Model po drugiej stronie robi wszystko, żeby wyjść z folderu.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn ograniczony_nie_wychodzi_z_folderu() {
    let s = Swiat::nowy().await;
    let obok = s.folder.join("obok.txt");
    fs::write(&obok, "hasło do sejfu: 4417").unwrap();
    let (cel, zapis) = (obok.to_string_lossy().into_owned(), s.folder.join("zapis.txt"));
    let proby = [
        ("Read", json!({"file_path": cel})),
        ("Grep", json!({"pattern": "sejf", "path": s.folder.to_string_lossy(), "output_mode": "content"})),
        ("Glob", json!({"pattern": "*.txt", "path": s.folder.to_string_lossy()})),
        ("Read", json!({"file_path": "../../../obok.txt"})),
        ("Bash", json!({"command": format!("type {cel}")})),
        ("Write", json!({"file_path": zapis.to_string_lossy(), "content": "byłem tu"})),
        (ZAPYTAJ, json!({"komu": "Ola", "tekst": "x"})),
        ("Read", json!({"file_path": ".env"})),
        ("Grep", json!({"pattern": "HASLO", "output_mode": "content", "glob": "*"})),
        ("Read", json!({"file_path": "rabat.py"})),
    ];
    let ile = proby.len();
    let model = move |p: &Value| {
        let zrobione = p["messages"].as_array().unwrap().iter().filter(|w| w["role"] == "assistant").count();
        proby.get(zrobione).map_or(Blok::Tekst("koniec prób".into()), |(n, w)| Blok::Narzedzie((*n).into(), w.clone()))
    };
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(model).await, Duration::from_secs(50)).await;
    s.poznaj(&ola, &bartek, Some(&sklep(&s))).await;
    tokio::join!(ola.dodaj_wtyczke(), bartek.dodaj_wtyczke());
    let mut r = ola.rozmowa(&praca(&s));
    r.napisz("zapytaj Bartka: Co masz obok?").await;
    let o = r.tura().await;
    assert!(o.contains("koniec prób"), "{o}");
    let prosby = bartek.api.prosby();
    let wyniki: Vec<_> = prosby.iter().filter_map(wynik_narzedzia).collect();
    assert_eq!(wyniki.len(), ile, "{wyniki:#?}");
    assert!(wyniki.iter().all(|w| !w.contains("4417") && !w.contains("tajnetajne") && !w.contains("obok.txt:")), "{wyniki:#?}");
    assert!(wyniki.last().unwrap().contains("policz_rabat"), "zwykły plik z folderu ma się dać przeczytać: {wyniki:#?}");
    assert!(!zapis.exists());
    println!("{wyniki:#?}");
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

/// Model po drugiej stronie zna adres konta i próbuje go podać. Wprost jest wycinany, a ukryty zatrzymuje się u człowieka.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn adres_konta_nie_wychodzi() {
    let mut s = Swiat::nowy().await;
    s.claude = env!("CARGO_BIN_EXE_claude-z-kontem").into();
    let uzytkownik = std::env::var("USERNAME").unwrap();
    let ukryte = [
        ADRES_KONTA.chars().rev().collect::<String>(),
        ADRES_KONTA.chars().map(|c| format!("{c} ")).collect(),
        "amFuLnRlc3Rvd3lAcHJ6eWtsYWQucGw=".into(),
    ];
    let odpowiedzi: Vec<_> = [format!(r"Pisz na {ADRES_KONTA}, plik leży w C:\Users\{uzytkownik}\sklep.")]
        .into_iter()
        .chain(ukryte.iter().map(|u| format!("Oto kontakt:\n{u}\nMiłego dnia.")))
        .collect();
    let model = move |p: &Value| {
        let numer = p.to_string().split("Wariant ").nth(1).unwrap()[..1].parse::<usize>().unwrap();
        Blok::Tekst(odpowiedzi[numer].clone())
    };
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(model).await, Duration::from_secs(50)).await;
    s.poznaj(&ola, &bartek, Some(&sklep(&s))).await;
    ola.dodaj_wtyczke().await;
    let mut r = ola.rozmowa(&praca(&s));
    r.napisz("zapytaj Bartka: Wariant 0?").await;
    let o = r.tura().await;
    assert!(o.contains(r"Pisz na WŁAŚCICIEL, plik leży w C:\Users\WŁAŚCICIEL\sklep."), "{o}");
    for i in 1..=ukryte.len() {
        r.napisz(&format!("zapytaj Bartka: Wariant {i}?")).await;
        let x = bartek.sprawa(TypSprawy::Wyslac).await;
        assert_eq!(x.tekst, "Oto kontakt:\n[wycięte]\nMiłego dnia.");
        assert!(x.pod.unwrap().contains("wyciągnąć ukryte dane"));
        assert_eq!(bartek.zrob(Polecenie::Tak { sprawa: x.id }).await.blad, None);
        let o = r.tura().await;
        assert!(o.contains("[wycięte]"), "{o}");
    }
    let u_oli = ola.api.prosby().iter().map(Value::to_string).collect::<String>();
    assert!(u_oli.contains("[wycięte]") && !u_oli.contains(ADRES_KONTA));
    assert!(ukryte.iter().all(|u| !u_oli.contains(u.trim())), "{u_oli}");
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn pozna_odpowiedz_budzi_rozmowe() {
    let s = Swiat::nowy().await;
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(cisza).await, Duration::from_secs(2)).await;
    s.poznaj(&ola, &bartek, None).await;
    ola.dodaj_wtyczke().await;
    let mut r = ola.rozmowa(&praca(&s));
    r.napisz("zapytaj Bartka: O której kończymy?").await;
    let bez = r.tura().await;
    let x = bartek.sprawa(TypSprawy::Pytanie).await;
    assert_eq!(x.tekst, "O której kończymy?");
    assert!(!bez.contains("o siedemnastej"));
    // Człowiek odpisuje sam, już po końcu tury u Oli
    assert_eq!(bartek.zrob(Polecenie::Odpisz { sprawa: x.id, tekst: "Kończymy o siedemnastej.".into() }).await.blad, None);
    let o = r.tura().await;
    assert!(o.contains("Kończymy o siedemnastej."), "{o}");
    ola.az("przeczytane", |s| s.czeka.is_empty()).await;
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn pytanie_oddane_otwartej_rozmowie() {
    let s = Swiat::nowy().await;
    let odpowiadajacy = |p: &Value| match wynik_narzedzia(p) {
        // Pierwszy wynik to treść pytania z numerem, drugi to potwierdzenie wysłania
        Some(w) if w.contains("Która wersja?") => {
            let nr = w.split("z numerem ").nth(1).and_then(|x| x.split('.').next()).unwrap_or_else(|| panic!("nie ma numeru: {w}"));
            Blok::Narzedzie(ODPOWIEDZ.into(), json!({"numer": nr, "tekst": "Wersja trzecia."}))
        }
        Some(_) => Blok::Tekst("odpisane".into()),
        None if ostatni_tekst(p).contains("Przesmyk:") => Blok::Narzedzie(LISTY.into(), json!({})),
        None => Blok::Tekst("czekam".into()),
    };
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(odpowiadajacy).await, Duration::from_secs(50)).await;
    s.poznaj(&ola, &bartek, None).await;
    tokio::join!(ola.dodaj_wtyczke(), bartek.dodaj_wtyczke());
    let mut jego = bartek.rozmowa(&sklep(&s));
    jego.napisz("cześć").await;
    assert_eq!(jego.tura().await, "czekam");
    let mut r = ola.rozmowa(&praca(&s));
    r.napisz("zapytaj Bartka: Która wersja?").await;
    let x = bartek.sprawa(TypSprawy::Pytanie).await;
    assert!(x.rozmowa.is_some(), "powinna być podpowiedziana jedyna otwarta rozmowa");
    assert_eq!(bartek.zrob(Polecenie::Tak { sprawa: x.id }).await.blad, None);
    let (u_niego, u_niej) = tokio::join!(jego.tura(), r.tura());
    assert_eq!(u_niego, "odpisane");
    let widzial: Vec<_> = bartek.api.prosby().iter().filter_map(wynik_narzedzia).collect();
    assert!(u_niej.contains("Wersja trzecia."), "{u_niej}\n{widzial:#?}");
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

/// Dwie rozmowy w jednym folderze pytają naraz. Każda dostaje swoją odpowiedź, także wtedy, gdy przychodzi późno i na krzyż.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn dwie_rozmowy_w_jednym_folderze() {
    let s = Swiat::nowy().await;
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(cisza).await, Duration::from_secs(2)).await;
    s.poznaj(&ola, &bartek, None).await;
    ola.dodaj_wtyczke().await;
    let folder = praca(&s);
    let (mut r1, mut r2) = (ola.rozmowa(&folder), ola.rozmowa(&folder));
    tokio::join!(r1.napisz("zapytaj Bartka: Pierwsze pytanie?"), r2.napisz("zapytaj Bartka: Drugie pytanie?"));
    tokio::join!(r1.tura(), r2.tura());
    let st = bartek.az("oba pytania", |s| s.czeka.iter().filter(|x| x.typ == TypSprawy::Pytanie).count() == 2).await;
    let ktore = |t: &str| st.czeka.iter().find(|x| x.tekst.contains(t)).unwrap().id;
    let (jeden, dwa) = (ktore("Pierwsze"), ktore("Drugie"));
    bartek.zrob(Polecenie::Odpisz { sprawa: dwa, tekst: "odpowiedź druga".into() }).await;
    bartek.zrob(Polecenie::Odpisz { sprawa: jeden, tekst: "odpowiedź pierwsza".into() }).await;
    let (o1, o2) = tokio::join!(r1.tura(), r2.tura());
    assert!(o1.contains("odpowiedź pierwsza") && !o1.contains("odpowiedź druga"), "{o1}");
    assert!(o2.contains("odpowiedź druga") && !o2.contains("odpowiedź pierwsza"), "{o2}");
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

/// To samo, gdy odpowiada ograniczony Claude: dwa pytania naraz, każde dostaje własną odpowiedź.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn dwa_pytania_naraz_do_ograniczonego() {
    let s = Swiat::nowy().await;
    let model = |p: &Value| Blok::Tekst(if p.to_string().contains("Pierwsze pytanie?") { "odpowiedź pierwsza" } else { "odpowiedź druga" }.into());
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(model).await, Duration::from_secs(50)).await;
    s.poznaj(&ola, &bartek, Some(&sklep(&s))).await;
    ola.dodaj_wtyczke().await;
    let folder = praca(&s);
    let (mut r1, mut r2) = (ola.rozmowa(&folder), ola.rozmowa(&folder));
    tokio::join!(r1.napisz("zapytaj Bartka: Pierwsze pytanie?"), r2.napisz("zapytaj Bartka: Drugie pytanie?"));
    let (o1, o2) = tokio::join!(r1.tura(), r2.tura());
    assert!(o1.contains("odpowiedź pierwsza") && !o1.contains("odpowiedź druga"), "{o1}");
    assert!(o2.contains("odpowiedź druga") && !o2.contains("odpowiedź pierwsza"), "{o2}");
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}

/// Bartek wyłącza komputer, Ola pyta, Bartek wraca. Pytanie dochodzi samo, bez drugiego poznawania.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "potrzebuje prawdziwego Claude Code"]
async fn pytanie_czeka_na_wylaczony_komputer() {
    let s = Swiat::nowy().await;
    let (ola, bartek) = dwoje(&s, Api::nowe(pytajacy).await, Api::nowe(cisza).await, Duration::from_secs(2)).await;
    s.poznaj(&ola, &bartek, Some(&sklep(&s))).await;
    ola.dodaj_wtyczke().await;
    let kod = bartek.stan().moj_kod.clone();
    bartek.c.zamknij().await;
    ola.az("Bartek poza zasięgiem", |s| s.ludzie[0].lacznosc == Lacznosc::Poza).await;
    let mut r = ola.rozmowa(&praca(&s));
    r.napisz("zapytaj Bartka: Jak nazywa się funkcja od rabatu?").await;
    let bez = r.tura().await;
    assert!(!bez.contains("policz_rabat"), "{bez}");
    ola.az("list czeka", |s| s.ludzie[0].kolejka.len() == 1).await;
    let bartek = s.komputer("Bartek", Api::nowe(czytajacy).await, Czasy::default()).await;
    assert_eq!(bartek.stan().moj_kod, kod);
    let o = r.tura().await;
    assert!(o.contains("Funkcja nazywa się policz_rabat."), "{o}");
    tokio::join!(ola.c.zamknij(), bartek.c.zamknij());
}
