//! Udawana usługa Anthropic. Słucha tylko na 127.0.0.1 i odpowiada według scenariusza, więc próby prawdziwego `claude.exe`
//! nic nie kosztują, zawsze idą tak samo i nie wychodzą z komputera.

use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering::Relaxed},
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader},
    net::{TcpListener, TcpStream},
};

/// Kawałek odpowiedzi modelu.
#[derive(Clone, Debug)]
pub enum Blok {
    Tekst(String),
    Narzedzie(String, Value),
}

pub type Scenariusz = Arc<dyn Fn(&Value) -> Blok + Send + Sync>;

#[derive(Clone)]
pub struct Api {
    pub adres: String,
    /// Wszystko, co Claude Code wysłał do modelu.
    prosby: Arc<Mutex<Vec<Value>>>,
}

impl Api {
    /// `co` dostaje całą prośbę do modelu, ale tylko taką z narzędziami. Poboczne, na przykład o tytuł rozmowy, dostają „OK”.
    pub async fn nowe(co: impl Fn(&Value) -> Blok + Send + Sync + 'static) -> Self {
        let l = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let (adres, prosby) = (format!("http://{}", l.local_addr().unwrap()), Arc::<Mutex<Vec<Value>>>::default());
        let (co, zapis): (Scenariusz, _) = (Arc::new(co), prosby.clone());
        tokio::spawn(async move {
            while let Ok((s, _)) = l.accept().await {
                tokio::spawn(obsluz(s, co.clone(), zapis.clone()));
            }
        });
        Self { adres, prosby }
    }

    pub fn prosby(&self) -> Vec<Value> {
        self.prosby.lock().unwrap().clone()
    }
}

async fn obsluz(s: TcpStream, co: Scenariusz, zapis: Arc<Mutex<Vec<Value>>>) -> std::io::Result<()> {
    let mut s = BufReader::new(s);
    let mut pierwsza = String::new();
    s.read_line(&mut pierwsza).await?;
    let sciezka = pierwsza.split_whitespace().nth(1).unwrap_or("/").to_owned();
    let mut dlugosc = 0;
    loop {
        let mut l = String::new();
        if s.read_line(&mut l).await? == 0 || l.trim().is_empty() {
            break;
        }
        if let Some((n, w)) = l.split_once(':')
            && n.eq_ignore_ascii_case("content-length")
        {
            dlugosc = w.trim().parse().unwrap_or(0);
        }
    }
    let mut tresc = vec![0; dlugosc];
    s.read_exact(&mut tresc).await?;
    let tresc: Value = serde_json::from_slice(&tresc).unwrap_or_default();
    let (stan, rodzaj, cialo) = if !sciezka.starts_with("/v1/messages") {
        ("404 Not Found", "application/json", json!({"type": "error", "error": {"type": "not_found_error", "message": "nie ma"}}).to_string())
    } else if sciezka.contains("count_tokens") {
        ("200 OK", "application/json", json!({"input_tokens": 10}).to_string())
    } else {
        let glowna = tresc["tools"].as_array().is_some_and(|t| !t.is_empty());
        let blok = if glowna { co(&tresc) } else { Blok::Tekst("OK".into()) };
        let strumien = tresc["stream"] == true;
        let o = odpowiedz(&tresc, blok, strumien);
        if glowna {
            zapis.lock().unwrap().push(tresc);
        }
        ("200 OK", if strumien { "text/event-stream" } else { "application/json" }, o)
    };
    let n = cialo.len();
    let glowka = format!("HTTP/1.1 {stan}\r\ncontent-type: {rodzaj}\r\ncontent-length: {n}\r\nconnection: close\r\n\r\n");
    s.write_all(glowka.as_bytes()).await?;
    s.write_all(cialo.as_bytes()).await?;
    s.shutdown().await
}

fn odpowiedz(prosba: &Value, blok: Blok, strumien: bool) -> String {
    static NUMER: AtomicU32 = AtomicU32::new(1);
    let n = NUMER.fetch_add(1, Relaxed);
    let mut wiadomosc = json!({
        "id": format!("msg_{n}"), "type": "message", "role": "assistant", "model": prosba["model"], "content": [],
        "stop_reason": null, "stop_sequence": null, "usage": {"input_tokens": 5, "output_tokens": 1},
    });
    let (stop, tresc, pusty, zmiana) = match blok {
        Blok::Tekst(t) => {
            ("end_turn", json!({"type": "text", "text": t}), json!({"type": "text", "text": ""}), json!({"type": "text_delta", "text": t}))
        }
        Blok::Narzedzie(nazwa, wejscie) => {
            let b = |w: Value| json!({"type": "tool_use", "id": format!("toolu_{n}"), "name": nazwa, "input": w});
            let zmiana = json!({"type": "input_json_delta", "partial_json": wejscie.to_string()});
            ("tool_use", b(wejscie), b(json!({})), zmiana)
        }
    };
    if !strumien {
        wiadomosc["content"] = json!([tresc]);
        wiadomosc["stop_reason"] = json!(stop);
        return wiadomosc.to_string();
    }
    [
        json!({"type": "message_start", "message": wiadomosc}),
        json!({"type": "content_block_start", "index": 0, "content_block": pusty}),
        json!({"type": "content_block_delta", "index": 0, "delta": zmiana}),
        json!({"type": "content_block_stop", "index": 0}),
        json!({"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": null}, "usage": {"output_tokens": 5}}),
        json!({"type": "message_stop"}),
    ]
    .iter()
    .map(|z| format!("event: {}\ndata: {z}\n\n", z["type"].as_str().unwrap_or_default()))
    .collect()
}

/// Cały tekst z kawałka wiadomości, bez względu na to, czy to napis, czy lista bloków.
fn tekst(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| if x["type"] == "text" { tekst(&x["text"]) } else { String::new() }).collect(),
        _ => String::new(),
    }
}

/// Wynik narzędzia, jeżeli to on jest ostatnią rzeczą, którą dostał model.
pub fn wynik_narzedzia(prosba: &Value) -> Option<String> {
    let ostatnia = prosba["messages"].as_array()?.iter().rev().find(|w| w["role"] == "user")?;
    let w = ostatnia["content"].as_array()?.iter().rev().find(|b| b["type"] == "tool_result")?;
    Some(tekst(&w["content"]))
}

/// To, co ostatnio napisał człowiek albo program, razem z dopiskami Claude Code.
pub fn ostatni_tekst(prosba: &Value) -> String {
    let w = prosba["messages"].as_array().and_then(|m| m.iter().rev().find(|w| w["role"] == "user"));
    w.map(|w| tekst(&w["content"])).unwrap_or_default()
}

pub fn narzedzia(prosba: &Value) -> Vec<String> {
    prosba["tools"].as_array().into_iter().flatten().filter_map(|t| Some(t["name"].as_str()?.to_owned())).collect()
}
