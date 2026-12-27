//! Próby gotowego programu: uruchamiamy go tak samo, jak robi to Claude Code.

use std::{
    io::{BufRead as _, BufReader, Write as _},
    path::PathBuf,
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::mpsc,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use wspolne::{
    Nr,
    profil::Profil,
    rura::{self, Odpowiedz, Prosba, ZdarzenieRozmowy},
};

struct Proba {
    dane: PathBuf,
    rura: String,
}

impl Proba {
    fn nowa() -> Self {
        let dane = std::env::temp_dir().join(format!("przesmyk-mcp-{}", Nr::losowy()));
        let rura = Profil::nowy("proba", Some(&dane)).unwrap().rura;
        Self { dane, rura }
    }
    fn program(&self, co: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_przesmyk-mcp"));
        c.args(co).env("PRZESMYK_PROFIL", "proba").env("PRZESMYK_DANE", &self.dane);
        c.env("CLAUDE_CODE_SESSION_ID", "sesja-1").env("CLAUDE_CODE_MESSAGING_SOCKET", "gniazdo").env("CLAUDE_CODE_MESSAGING_TOKEN", "żeton");
        c.env("CLAUDE_PROJECT_DIR", "C:/projekt").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        c
    }
    fn zaczep(&self, ktory: &str, wejscie: &Value) -> (String, Duration) {
        let t = Instant::now();
        let mut p = self.program(&["zaczep", ktory]).spawn().unwrap();
        p.stdin.take().unwrap().write_all(wejscie.to_string().as_bytes()).unwrap();
        let w = p.wait_with_output().unwrap();
        assert!(w.status.success() && w.stderr.is_empty(), "{w:?}");
        (String::from_utf8(w.stdout).unwrap(), t.elapsed())
    }
    /// Udawany program: odpowiada na każdą prośbę i mówi próbie, co dostał.
    fn przesmyk(&self, odpowiedz: impl Fn(&Prosba) -> Option<Odpowiedz> + Send + 'static) -> mpsc::Receiver<Option<Prosba>> {
        let (tx, rx) = mpsc::channel();
        let nazwa = self.rura.clone();
        let (gotowe, czekam) = mpsc::channel();
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(async move {
                let mut s = rura::serwer(&nazwa, true).unwrap();
                gotowe.send(()).unwrap();
                loop {
                    s.connect().await.unwrap();
                    let (r, mut w) = tokio::io::split(std::mem::replace(&mut s, rura::serwer(&nazwa, false).unwrap()));
                    let mut r = tokio::io::BufReader::new(r);
                    while let Ok(Some(p)) = rura::czytaj_linie::<Prosba>(&mut r).await {
                        if let Some(o) = odpowiedz(&p) {
                            rura::pisz_linie(&mut w, &o).await.unwrap();
                        }
                        let _ = tx.send(Some(p));
                    }
                    let _ = tx.send(None);
                }
            });
        });
        czekam.recv().unwrap();
        rx
    }
}

struct Serwer(Child, ChildStdin, BufReader<ChildStdout>);

impl Serwer {
    fn nowy(p: &Proba) -> Self {
        let mut c = p.program(&["serwer"]).spawn().unwrap();
        let (i, o) = (c.stdin.take().unwrap(), BufReader::new(c.stdout.take().unwrap()));
        Self(c, i, o)
    }
    fn wyslij(&mut self, v: &Value) {
        writeln!(self.1, "{v}").unwrap();
    }
    fn odbierz(&mut self) -> Value {
        let mut l = String::new();
        self.2.read_line(&mut l).unwrap();
        serde_json::from_str(&l).unwrap()
    }
    fn pytaj(&mut self, id: u32, metoda: &str, p: Value) -> Value {
        self.wyslij(&json!({"jsonrpc": "2.0", "id": id, "method": metoda, "params": p}));
        let o = self.odbierz();
        assert_eq!((&o["jsonrpc"], &o["id"]), (&json!("2.0"), &json!(id)));
        o
    }
}

#[test]
fn mcp_przechodzi_uzgodnienie_i_liste_narzedzi() {
    let mut s = Serwer::nowy(&Proba::nowa());
    // Nowsze Claude Code najpierw pyta o coś, czego nie znamy, i musi szybko dostać błąd
    assert_eq!(s.pytaj(1, "server/discover", json!({}))["error"]["code"], -32601);
    let o = s.pytaj(2, "initialize", json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {}}));
    assert_eq!(o["result"]["protocolVersion"], "2025-06-18");
    assert!(o["result"]["instructions"].as_str().unwrap().chars().count() < 4096);
    s.wyslij(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
    let o = s.pytaj(3, "tools/list", json!({}));
    let t = o["result"]["tools"].as_array().unwrap();
    let nazwy: Vec<_> = t.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(nazwy, ["przesmyk_znajomi", "przesmyk_zapytaj", "przesmyk_listy", "przesmyk_odpowiedz", "przesmyk_wyslij_plik", "przesmyk_stan"]);
    assert!(t.iter().all(|t| t["inputSchema"]["type"] == "object" && t["inputSchema"]["additionalProperties"] == false));
    // Zepsuta linia nie zabija serwera, a koniec wejścia zamyka go od razu
    s.1.write_all(b"{zepsute\n").unwrap();
    assert_eq!(s.odbierz()["error"]["code"], -32700);
    assert_eq!(s.pytaj(4, "ping", json!({}))["result"], json!({}));
    let Serwer(mut c, wejscie, _o) = s;
    drop(wejscie);
    let t = Instant::now();
    assert!(c.wait().unwrap().success());
    assert!(t.elapsed() < Duration::from_millis(300), "{:?}", t.elapsed());
}

#[test]
fn narzedzie_bez_programu_mowi_co_zrobic() {
    let mut s = Serwer::nowy(&Proba::nowa());
    let o = s.pytaj(1, "tools/call", json!({"name": "przesmyk_znajomi", "arguments": {}}));
    assert_eq!(o["result"]["isError"], true);
    assert!(o["result"]["content"][0]["text"].as_str().unwrap().contains("nie jest uruchomiony"));
}

#[test]
fn zaczep_bez_programu_milczy_i_jest_szybki() {
    let p = Proba::nowa();
    let mut czasy = vec![];
    for ktory in ["start", "wiadomosc", "spokoj", "koniec", "nieznany"] {
        let (t, ile) = p.zaczep(ktory, &json!({"session_id": "a", "cwd": "C:/x", "prompt": "hej"}));
        assert_eq!(t, "", "{ktory}");
        czasy.push(ile);
    }
    czasy.sort();
    println!("zaczep bez programu: {czasy:?}");
    assert!(czasy[2] < Duration::from_millis(100), "{czasy:?}");
}

#[test]
fn zaczep_mowi_kto_pisze_i_dopisuje_zdanie() {
    let p = Proba::nowa();
    let rx = p.przesmyk(|_| Some(Odpowiedz::Dobrze { dopisz: Some("Przesmyk: czeka odpowiedź (Ola).".into()) }));
    let (t, _) = p.zaczep("wiadomosc", &json!({"session_id": "s2", "cwd": "C:/x", "prompt": "zrób coś", "nowe_pole": 1}));
    let v: Value = serde_json::from_str(&t).unwrap();
    assert_eq!(v["hookSpecificOutput"]["additionalContext"], "Przesmyk: czeka odpowiedź (Ola).");
    let Some(Prosba::Rozmowa(r)) = rx.recv().unwrap() else { panic!() };
    assert_eq!((r.zdarzenie, r.sesja.as_str(), r.folder.as_str(), r.czlowiek), (ZdarzenieRozmowy::Wiadomosc, "s2", "C:/x", true));
    assert_eq!(r.skrzynka.map(|s| (s.gniazdo, s.zeton)), Some(("gniazdo".into(), "żeton".into())));
    assert!(r.proces.unwrap().starts_with(&format!("{}-", std::process::id())), "rodzicem jest ten, kto uruchomił zaczep");
    rx.recv().unwrap();
    p.zaczep("wiadomosc", &json!({"session_id": "s2", "cwd": "", "prompt": "Przesmyk: czeka odpowiedź (Ola)."}));
    assert!(matches!(rx.recv().unwrap(), Some(Prosba::Rozmowa(r)) if !r.czlowiek));
    // Ograniczony Claude nie zgłasza się jako rozmowa
    rx.recv().unwrap();
    let mut c = p.program(&["zaczep", "start"]).env("PRZESMYK_OGRANICZONY", "1").spawn().unwrap();
    drop(c.stdin.take());
    assert!(c.wait().unwrap().success());
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
}

#[test]
fn zaczep_mowi_skad_jest_rozmowa() {
    let p = Proba::nowa();
    let rx = p.przesmyk(|_| Some(Odpowiedz::Dobrze { dopisz: None }));
    for (wejscie, zrodlo) in [(json!({"session_id": "s", "source": "fork"}), Some("fork")), (json!({"session_id": "s"}), None)] {
        assert_eq!(p.zaczep("start", &wejscie).0, "", "zaczep milczy");
        let Some(Prosba::Rozmowa(r)) = rx.recv().unwrap() else { panic!() };
        assert_eq!(r.zrodlo.as_deref(), zrodlo);
        rx.recv().unwrap();
    }
}

#[test]
fn narzedzie_potwierdza_odbior_a_odwolane_nie() {
    let p = Proba::nowa();
    let rx = p.przesmyk(|p| match p {
        Prosba::Narzedzie { argumenty, .. } => {
            std::thread::sleep(Duration::from_millis(argumenty["ms"].as_u64().unwrap_or(0)));
            Some(Odpowiedz::Wynik { tekst: "odpowiedź".into(), blad: false })
        }
        _ => None,
    });
    let mut s = Serwer::nowy(&p);
    let o = s.pytaj(1, "tools/call", json!({"name": "przesmyk_zapytaj", "arguments": {"komu": "Ola"}}));
    assert_eq!(o["result"], json!({"content": [{"type": "text", "text": "odpowiedź"}], "isError": false}));
    let Some(Prosba::Narzedzie { sesja, folder, nazwa, argumenty, proces }) = rx.recv().unwrap() else { panic!() };
    assert_eq!((sesja.as_str(), folder.as_str(), nazwa.as_str()), ("sesja-1", "C:/projekt", "przesmyk_zapytaj"));
    assert_eq!(argumenty, json!({"komu": "Ola"}));
    assert!(proces.is_some());
    assert!(matches!(rx.recv().unwrap(), Some(Prosba::Odebrane)));
    assert!(rx.recv().unwrap().is_none());
    // Claude Code zrezygnował w trakcie: wyniku nie ma na wyjściu, a program widzi zerwanie bez potwierdzenia
    s.wyslij(&json!({"jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": {"name": "przesmyk_zapytaj", "arguments": {"ms": 300}}}));
    std::thread::sleep(Duration::from_millis(100));
    s.wyslij(&json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 2}}));
    assert!(matches!(rx.recv().unwrap(), Some(Prosba::Narzedzie { .. })));
    assert!(rx.recv().unwrap().is_none(), "bez „odebrane”");
    assert_eq!(s.pytaj(3, "ping", json!({}))["result"], json!({}));
}
