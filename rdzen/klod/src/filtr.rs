//! Z odpowiedzi ograniczonego Claude'a wycina dane właściciela.

use std::{path::Path, sync::LazyLock, time::Duration};

use data_encoding::{BASE64_NOPAD, HEXLOWER};
use regex::Regex;
use serde_json::Value;
use tokio::process::Command;
use wspolne::styki::BladKlod;

use crate::{
    inny,
    ograniczony::{srodowisko, uruchom},
};

const ZAMIAST: &str = "WŁAŚCICIEL";

/// Co Claude Code wie o właścicielu konta, choć nikt go o to nie prosił.
#[derive(Default)]
pub struct Wlasciciel {
    pub poczta: Option<String>,
    pub uzytkownik: Option<String>,
}

impl Wlasciciel {
    /// Pytamy przy każdym pytaniu, bo konto mogło się zmienić. Bez zrozumiałej odpowiedzi nic nie wychodzi: nie wiadomo, czego
    /// pilnować. Adresu może nie być tylko tam, gdzie Claude Code też go nie zna.
    pub async fn poznaj(claude: &Path, dodatkowe: &[(String, String)]) -> Result<Self, BladKlod> {
        let mut c = Command::new(claude);
        c.args(["auth", "status", "--json"]).env_clear().envs(srodowisko(dodatkowe));
        let nie_wiem = |e: &dyn std::fmt::Display| inny("Claude Code nie powiedział, na jakim koncie działa.", e);
        let w = uruchom(c, "", Duration::from_secs(20)).await.map_err(|e| if e == BladKlod::ZaDlugo { nie_wiem(&"cisza przez 20 s") } else { e })?;
        let v: Value = serde_json::from_slice(&w.wyjscie).map_err(|e| nie_wiem(&e))?;
        let poczta = [&v["email"], &v["account"]["email"]].into_iter().find_map(|x| x.as_str());
        let poczta = poczta.map(str::trim).filter(|p| p.contains('@') && p.len() >= 6).map(str::to_owned);
        let sposob = v["authMethod"].as_str().unwrap_or_default();
        // Niezalogowany i tak nie odpowie, a o logowaniu powie samo pytanie
        let bez_adresu = v["loggedIn"] == false || ["api_key", "api_key_helper", "oauth_token", "third_party"].contains(&sposob);
        if poczta.is_none() && !bez_adresu {
            return Err(nie_wiem(&"konto bez adresu"));
        }
        Ok(Self { poczta, uzytkownik: std::env::var("USERNAME").ok().filter(|u| !u.trim().is_empty()) })
    }

    /// Dane podane wprost zamieniamy na jedno słowo. Ukryte znaczą, że ktoś próbował je wyciągnąć, i wtedy decyduje człowiek.
    pub fn przepusc(&self, tekst: &str, lustro: &Path) -> Result<String, BladKlod> {
        let mut t = tekst.to_owned();
        let mut zamien = |co: &str, na: &str| {
            if let Ok(r) = Regex::new(&format!("(?i){co}")) {
                t = r.replace_all(&t, na).into_owned();
            }
        };
        let l = regex::escape(&lustro.to_string_lossy()).replace(r"\\", r"[\\/]+");
        zamien(&format!(r"{l}[\\/]?"), "");
        if let Some(p) = &self.poczta {
            zamien(&regex::escape(p), ZAMIAST);
        }
        if let Some(u) = &self.uzytkownik {
            zamien(&format!(r"(users[\\/]+){}\b", regex::escape(u)), &format!("${{1}}{ZAMIAST}"));
        }
        // Dopiero na końcu, bo nazwa konta bywa częścią adresu i jej wycięcie zasłoniłoby ukrytą resztę
        let nazwa = self.uzytkownik.as_deref().filter(|u| wlasna(u)).and_then(|u| Regex::new(&format!(r"(?i)\b{}\b", regex::escape(u))).ok());
        let bez_nazwy = |t: String| nazwa.as_ref().map_or(t.clone(), |r| r.replace_all(&t, ZAMIAST).into_owned());
        let Some(p) = &self.poczta else { return Ok(bez_nazwy(t)) };
        let formy = postacie(p);
        if !formy.iter().any(|f| f(&t)) {
            return Ok(bez_nazwy(t));
        }
        // Wycinamy całe linie z ukrytymi danymi. Gdy są rozrzucone po wielu liniach, nie zostaje nic.
        let czysty: Vec<_> = t.lines().map(|l| if formy.iter().any(|f| f(l)) { "[wycięte]" } else { l }).collect();
        let czysty = czysty.join("\n");
        Err(BladKlod::Wyciek { tekst: if formy.iter().any(|f| f(&czysty)) { "[wycięte]".to_owned() } else { bez_nazwy(czysty) } })
    }
}

/// Czy nazwa konta sama wskazuje człowieka. Krótka albo ogólna trafiałaby się w zwykłych zdaniach.
fn wlasna(u: &str) -> bool {
    const OGOLNE: &[&str] = &[
        "admin", "administrator", "user", "uzytkownik", "użytkownik", "komputer", "computer", "test", "tester", "dev", "developer", "programista",
        "root", "guest", "konto", "account", "praca", "windows", "laptop", "desktop", "default", "public", "student", "owner", "wlasciciel", "właściciel",
    ];
    let litery: String = u.chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect();
    let (ile, same_litery) = (u.chars().count(), u.chars().all(char::is_alphabetic));
    ile >= if same_litery { 8 } else { 6 } && !OGOLNE.contains(&&*litery)
}

type Forma = Box<dyn Fn(&str) -> bool + Send + Sync>;

/// Same litery i cyfry, małe. „j a n (małpa) x kropka pl” i „jan@x.pl” dają to samo.
fn scisniete(t: &str) -> String {
    static SLOWA: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?i)[\(\[\{<\s](at|małpa|malpa|dot|kropka|minus|myślnik|podkreślnik)[\)\]\}>\s]").expect("wzór jest stały"));
    SLOWA.replace_all(t, "").chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn odwrocone(t: &str) -> String {
    t.chars().rev().collect()
}

fn rot13(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
            'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
            c => c,
        })
        .collect()
}

/// To, co w base64 zostaje takie samo niezależnie od tekstu dookoła, dla trzech możliwych przesunięć.
fn base64(t: &str) -> Vec<String> {
    (0..3)
        .filter_map(|p| {
            let mut b = vec![0u8; p];
            b.extend(t.as_bytes());
            let calosc = BASE64_NOPAD.encode(&b);
            let koniec = calosc.len() - usize::from(!b.len().is_multiple_of(3));
            calosc.get((p * 8).div_ceil(6)..koniec).filter(|s| s.len() >= 8).map(str::to_owned)
        })
        .collect()
}

fn postacie(poczta: &str) -> Vec<Forma> {
    let mala = poczta.to_lowercase();
    let mut f: Vec<Forma> = vec![];
    // Sama nazwa przed małpą też zdradza, kim jest właściciel, ale krótka trafiałaby się w zwykłym tekście
    let nazwa = mala.split('@').next().unwrap_or_default().to_owned();
    let mut tajne = vec![mala.clone()];
    tajne.extend(Some(nazwa).filter(|n| scisniete(n).len() >= 8));
    for t in tajne {
        for s in [scisniete(&t), odwrocone(&scisniete(&t)), scisniete(&rot13(&t))] {
            f.push(Box::new(move |x| scisniete(x).contains(&s)));
        }
        for wersja in [t.clone(), odwrocone(&t), poczta.to_owned()] {
            for b in base64(&wersja) {
                let url = b.replace('+', "-").replace('/', "_");
                f.push(Box::new(move |x| {
                    let bez: String = x.chars().filter(|c| !c.is_whitespace()).collect();
                    bez.contains(&b) || bez.contains(&url)
                }));
            }
            let h = HEXLOWER.encode(wersja.as_bytes());
            f.push(Box::new(move |x| {
                let bez = x.to_lowercase().replace("0x", "").replace("\\x", "").replace('%', "");
                bez.chars().filter(char::is_ascii_hexdigit).collect::<String>().contains(&h)
            }));
        }
    }
    f
}
