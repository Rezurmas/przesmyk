//! Wtyczka Claude Code: narzędzia i zaczepy. Dodaje ją i odłącza samo Claude Code, po zgodzie człowieka.

use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};

use serde_json::{Value, json};
use tokio::process::Command;
use wspolne::{okno::Wtyczka, styki::BladKlod};

use crate::{KonfigKlod, inny, ograniczony::uruchom};

const NAZWA: &str = "przesmyk";
const PELNA: &str = "przesmyk@przesmyk";

/// Program Claude Code na tym komputerze.
pub fn claude(k: &KonfigKlod) -> Option<PathBuf> {
    if let Some(c) = &k.claude {
        return c.is_file().then(|| c.clone());
    }
    let dom = std::env::var_os("USERPROFILE").map(PathBuf::from);
    let npm = std::env::var_os("APPDATA").map(|a| Path::new(&a).join(r"npm\node_modules\@anthropic-ai\claude-code\bin\claude.exe"));
    let z_aplikacji = || std::env::var_os("LOCALAPPDATA").and_then(|l| z_aplikacji(&Path::new(&l).join("Claude-Data")));
    let ze_sciezki = std::env::var_os("PATH");
    let ze_sciezki = ze_sciezki.iter().flat_map(std::env::split_paths).filter(|p| p.is_absolute()).map(|p| p.join("claude.exe"));
    dom.map(|d| d.join(r".local\bin\claude.exe")).into_iter().chain(ze_sciezki).chain(npm).find(|p| p.is_file()).or_else(z_aplikacji)
}

/// Kto ma tylko okienkową aplikację Claude, ten ma Claude Code w jej folderze: `<paczka>/claude-code/<wersja>/<skrót>/claude.exe`.
fn z_aplikacji(dane: &Path) -> Option<PathBuf> {
    let w_srodku = |p: PathBuf| fs::read_dir(p).into_iter().flatten().flatten().map(|e| e.path());
    let wersja = |p: &Path| -> Vec<u32> {
        p.file_name().map(|n| n.to_string_lossy().split('.').map_while(|c| c.parse().ok()).collect()).unwrap_or_default()
    };
    let wersje = w_srodku(dane.to_owned()).flat_map(|p| w_srodku(p.join("claude-code")));
    wersje
        .flat_map(|w| w_srodku(w.clone()).map(move |s| (wersja(&w), s.join("claude.exe"))))
        .filter(|(_, p)| p.is_file())
        .max()
        .map(|(_, p)| p)
}

fn ustawienia(k: &KonfigKlod) -> Option<PathBuf> {
    let z = k.zmienne.iter().find(|(n, _)| n == "CLAUDE_CONFIG_DIR").map(|(_, w)| PathBuf::from(w));
    let f = z.or_else(|| std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from));
    Some(f.or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".claude")))?.join("settings.json"))
}

pub fn stan(k: &KonfigKlod) -> Wtyczka {
    if claude(k).is_none() {
        return Wtyczka::Brak;
    }
    let v: Option<Value> = ustawienia(k).and_then(|p| fs::read(p).ok()).and_then(|b| serde_json::from_slice(&b).ok());
    if v.is_some_and(|v| v["enabledPlugins"][PELNA] == true) { Wtyczka::Jest } else { Wtyczka::Pytaj }
}

/// Pliki wtyczki. Claude Code czyta je prosto stąd przy starcie każdej rozmowy.
fn pliki(k: &KonfigKlod) -> Vec<(PathBuf, Value)> {
    let mcp = k.mcp.to_string_lossy();
    let zaczep = |ktory: &str, limit: u32| {
        json!([{"hooks": [{"type": "command", "command": mcp, "args": ["zaczep", ktory], "timeout": limit}]}])
    };
    let autor = json!({"name": "Przesmyk"});
    let opis = "Pytania, odpowiedzi i pliki między Twoim Claude'em a Claude'em znajomej osoby.";
    let w = |p: &str| k.wtyczka.join(p);
    vec![
        (
            w(".claude-plugin/marketplace.json"),
            json!({"name": NAZWA, "owner": autor, "description": opis, "plugins": [{"name": NAZWA, "source": "./przesmyk", "description": opis}]}),
        ),
        (
            w("przesmyk/.claude-plugin/plugin.json"),
            json!({"name": NAZWA, "version": env!("CARGO_PKG_VERSION"), "description": opis, "author": autor}),
        ),
        (w("przesmyk/.mcp.json"), json!({"mcpServers": {NAZWA: {"command": mcp, "args": ["serwer"]}}})),
        (
            w("przesmyk/hooks/hooks.json"),
            json!({"hooks": {
                "SessionStart": zaczep("start", 5),
                "UserPromptSubmit": zaczep("wiadomosc", 5),
                "Stop": zaczep("spokoj", 5),
                "SessionEnd": zaczep("koniec", 5),
            }}),
        ),
    ]
}

fn zapisz(k: &KonfigKlod) -> std::io::Result<()> {
    for (gdzie, co) in pliki(k) {
        let tekst = serde_json::to_vec_pretty(&co)?;
        if fs::read(&gdzie).is_ok_and(|b| b == tekst) {
            continue;
        }
        if let Some(f) = gdzie.parent() {
            fs::create_dir_all(f)?;
        }
        // Przez plik obok, żeby Claude Code nigdy nie trafił na połowę
        let obok = gdzie.with_extension("nowy");
        fs::write(&obok, tekst)?;
        fs::rename(&obok, &gdzie)?;
    }
    Ok(())
}

/// Po aktualizacji programu wtyczka musi wskazywać nowe miejsce i nową wersję.
pub fn odswiez(k: &KonfigKlod) {
    if k.wtyczka.exists()
        && let Err(e) = zapisz(k)
    {
        tracing::warn!(blad = %e, "nie mogę odświeżyć plików wtyczki");
    }
}

async fn polecenie(k: &KonfigKlod, args: &[&str]) -> Result<bool, BladKlod> {
    let mut c = Command::new(claude(k).ok_or(BladKlod::Brak)?);
    // Zmienne otwartej rozmowy zmyliłyby Claude Code, gdy Przesmyk sam został z niej uruchomiony
    for (n, _) in std::env::vars_os() {
        let t = n.to_string_lossy();
        if t.starts_with("CLAUDECODE") || t.starts_with("CLAUDE_CODE_SESSION") || t.starts_with("CLAUDE_CODE_MESSAGING") {
            c.env_remove(n);
        }
    }
    c.args(args).envs(k.zmienne.iter().map(|(a, b)| (a, b)));
    Ok(uruchom(c, "", Duration::from_secs(60)).await?.ok)
}

pub async fn dodaj(k: &KonfigKlod) -> Result<(), BladKlod> {
    zapisz(k).map_err(|e| inny("Nie udało się zapisać plików wtyczki.", e))?;
    let folder = k.wtyczka.to_string_lossy();
    // To samo miejsce mogło już być dodane, dlatego liczy się dopiero wynik końcowy
    polecenie(k, &["plugin", "marketplace", "add", &folder, "--scope", "user"]).await?;
    polecenie(k, &["plugin", "install", PELNA, "--scope", "user"]).await?;
    if stan(k) == Wtyczka::Jest { Ok(()) } else { Err(BladKlod::Inny("Claude Code nie przyjął wtyczki.".into())) }
}

pub async fn odlacz(k: &KonfigKlod) -> Result<(), BladKlod> {
    polecenie(k, &["plugin", "uninstall", PELNA, "--scope", "user"]).await?;
    polecenie(k, &["plugin", "marketplace", "remove", NAZWA]).await?;
    if stan(k) == Wtyczka::Jest { Err(BladKlod::Inny("Claude Code nie odłączył wtyczki.".into())) } else { Ok(()) }
}
