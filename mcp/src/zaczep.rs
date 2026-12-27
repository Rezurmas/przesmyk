//! Zaczepy Claude Code. Nigdy nie przeszkadzają: gdy programu nie ma albo milczy, kończą się po cichu.

use std::{io::Read as _, sync::mpsc, time::Duration};

use serde::Deserialize;
use wspolne::rura::{Klient, Odpowiedz, Prosba, Rozmowa, Skrzynka, ZdarzenieRozmowy};

/// Przy zamykaniu Claude Code daje wszystkim zaczepom razem półtorej sekundy.
const CIERPLIWOSC: Duration = Duration::from_millis(900);
/// Wiadomość człowieka bywa długa, a z całej potrzebny jest tylko początek i numer rozmowy.
const NAJWIECEJ: u64 = 32 << 20;

#[derive(Deserialize)]
struct Wejscie {
    session_id: String,
    #[serde(default)]
    cwd: String,
    #[serde(default)]
    prompt: String,
    source: Option<String>,
}

pub fn uruchom(ktory: &str) {
    let zdarzenie = match ktory {
        "start" => ZdarzenieRozmowy::Start,
        "wiadomosc" => ZdarzenieRozmowy::Wiadomosc,
        "spokoj" => ZdarzenieRozmowy::Spokoj,
        "koniec" => ZdarzenieRozmowy::Koniec,
        _ => return,
    };
    let (tx, rx) = mpsc::channel();
    // Osobny wątek, bo potoku nie da się odczytać z limitem czasu. Gdy się spóźni, zniknie razem z programem.
    std::thread::spawn(move || tx.send(zglos(zdarzenie)));
    if let Ok(Some(zdanie)) = rx.recv_timeout(CIERPLIWOSC) {
        let w = serde_json::json!({
            "hookSpecificOutput": { "hookEventName": "UserPromptSubmit", "additionalContext": zdanie }
        });
        println!("{w}");
    }
}

fn zglos(zdarzenie: ZdarzenieRozmowy) -> Option<String> {
    let mut tekst = String::new();
    std::io::stdin().lock().take(NAJWIECEJ).read_to_string(&mut tekst).ok()?;
    let w: Wejscie = serde_json::from_str(&tekst).ok()?;
    let mut k = Klient::polacz(&crate::rura()?, Duration::from_millis(300)).ok()?;
    let zmienna = |n: &str| std::env::var(n).ok().filter(|s| !s.is_empty());
    let skrzynka = zmienna("CLAUDE_CODE_MESSAGING_SOCKET")
        .zip(zmienna("CLAUDE_CODE_MESSAGING_TOKEN"))
        .map(|(gniazdo, zeton)| Skrzynka { gniazdo, zeton });
    let r = Rozmowa {
        zdarzenie,
        sesja: w.session_id,
        proces: crate::proces::rodzic(),
        folder: w.cwd,
        skrzynka,
        czlowiek: zdarzenie == ZdarzenieRozmowy::Wiadomosc && pisze_czlowiek(&w.prompt),
        zrodlo: w.source,
    };
    match k.zapytaj(&Prosba::Rozmowa(r)).ok()? {
        Odpowiedz::Dobrze { dopisz } => dopisz,
        _ => None,
    }
}

/// Ten sam zaczep odzywa się też przy dzwonku, raporcie podwykonawcy i zadaniu z kalendarza. Od człowieka zależy,
/// kiedy wymiana bez jego udziału musi stanąć, więc w razie wątpliwości to nie był człowiek.
fn pisze_czlowiek(t: &str) -> bool {
    let t = t.trim_start();
    let obce = ["Przesmyk: ", "Another Claude session", "[SYSTEM NOTIFICATION", "<task-notification", "<cross-session", "<scheduled", "<system"];
    !t.is_empty() && !obce.iter().any(|o| t.starts_with(o)) && !t.lines().take(3).any(|l| l.starts_with("Przesmyk: "))
}

#[cfg(test)]
mod testy {
    use super::pisze_czlowiek;

    #[test]
    fn dzwonek_to_nie_czlowiek() {
        for t in [
            "Przesmyk: czeka odpowiedź (Ola). Odczytaj ją narzędziem przesmyk_listy.",
            "Another Claude session sent a message:\nPrzesmyk: masz nowy list.",
            "<task-notification>\n<task-id>1</task-id>",
            "",
        ] {
            assert!(!pisze_czlowiek(t), "{t}");
        }
        assert!(pisze_czlowiek("Zapytaj Olę, czy Przesmyk: działa"));
    }
}
