use std::{
    collections::HashMap,
    net::Ipv4Addr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::Duration,
};

use calosc::{Calosc, Ustawienia};
use iroh_relay::server::{RelayConfig, Server, ServerConfig};
use serde_json::{Value, json};
use siec::Przekazniki;
use silnik::{Czasy, Wyjscia};
use spotkanie::KatalogPamiec;
use tokio::{
    io::{AsyncBufReadExt as _, AsyncWriteExt as _, BufReader, Lines},
    process::{Child, ChildStdin, ChildStdout, Command},
    time::timeout,
};
use wspolne::{
    Nr,
    okno::{Etap, Polecenie, Sprawa, StanOkna, Tryb, TypSprawy, Wtyczka, Wynik},
    profil::Profil,
};

use crate::api::Api;

/// Nazwa narzędzia tak, jak widzi ją model.
const WTYCZKA: &str = "mcp__plugin_przesmyk_przesmyk";

/// Prawdziwy program Claude Code. `PROBY_CLAUDE` wskazuje inny.
pub fn claude() -> PathBuf {
    let p = std::env::var_os("PROBY_CLAUDE").map(PathBuf::from);
    p.unwrap_or_else(|| PathBuf::from(std::env::var_os("USERPROFILE").unwrap()).join(r".local\bin\claude.exe"))
}

/// Prawdziwy program, zbudowany obok prób.
pub fn gotowy(nazwa: &str) -> PathBuf {
    let ja = std::env::current_exe().unwrap();
    let mut obok = ja.ancestors().skip(1).take(2).map(|f| f.join(nazwa));
    obok.find(|p| p.is_file()).unwrap_or_else(|| panic!("nie ma {nazwa}, najpierw: cargo build -p przesmyk -p przesmyk-mcp"))
}

pub struct Swiat {
    przekaznik: Server,
    przekazniki: Przekazniki,
    katalog: KatalogPamiec,
    pub adres_przekaznika: String,
    pub folder: PathBuf,
    /// Claude Code, którego używa program. Rozmowy właściciela zawsze są w prawdziwym.
    pub claude: PathBuf,
}

impl Drop for Swiat {
    fn drop(&mut self) {
        // Program zamyka bazę chwilę po tym, jak powie, że skończył
        for _ in 0..100 {
            if std::fs::remove_dir_all(&self.folder).is_ok() || !self.folder.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        eprintln!("folder próby został na dysku: {}", self.folder.display());
    }
}

impl Swiat {
    /// Internetu nie ma: pod adresem przekaźnika nikt nie słucha.
    pub async fn odciety() -> Self {
        let mut s = Self::nowy().await;
        s.przekazniki = Przekazniki::tylko(["http://127.0.0.1:9".parse().unwrap()]);
        s
    }

    pub async fn nowy() -> Self {
        let mut c = ServerConfig::default();
        c.relay = Some(RelayConfig::new((Ipv4Addr::LOCALHOST, 0)));
        let s = Server::spawn(c).await.unwrap();
        let adres = format!("http://{}", s.http_addr().unwrap());
        let folder = std::env::temp_dir().join(format!("przesmyk-calosc-{}", Nr::losowy()));
        std::fs::create_dir_all(&folder).unwrap();
        let przekazniki = Przekazniki::tylko([adres.parse().unwrap()]);
        Self { przekaznik: s, przekazniki, katalog: KatalogPamiec::default(), adres_przekaznika: adres, folder, claude: claude() }
    }

    /// Ile bajtów dotąd wpadło do przekaźnika.
    pub fn przez_przekaznik(&self) -> u64 {
        self.przekaznik.metrics().server.bytes_recv.get()
    }

    pub async fn komputer(&self, nazwa: &str, api: Api, czasy: Czasy) -> Komputer {
        self.sprobuj(nazwa, api, czasy).await.unwrap()
    }

    /// Ta sama nazwa to ten sam komputer: te same dane, klucz i kod.
    pub async fn sprobuj(&self, nazwa: &str, api: Api, czasy: Czasy) -> anyhow::Result<Komputer> {
        let folder = self.folder.join(nazwa);
        let mut profil = Profil::nowy("proba", Some(&folder)).unwrap();
        profil.tylko_petla = true;
        let ustawienia_claude = folder.join("claude");
        std::fs::create_dir_all(&ustawienia_claude).unwrap();
        let zmienne = vec![
            ("CLAUDE_CONFIG_DIR".to_owned(), ustawienia_claude.to_string_lossy().into_owned()),
            ("ANTHROPIC_BASE_URL".to_owned(), api.adres.clone()),
            ("ANTHROPIC_API_KEY".to_owned(), ["sk", "ant", "proba"].join("-")),
            ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".to_owned(), "1".to_owned()),
            // Zaczepy i narzędzia mają trafić do programu z próby, a nie do prawdziwego
            ("PRZESMYK_PROFIL".to_owned(), "proba".to_owned()),
            ("PRZESMYK_DANE".to_owned(), folder.to_string_lossy().into_owned()),
        ];
        let u = Ustawienia {
            profil,
            wersja: "0.0.0".into(),
            przekazniki: self.przekazniki.clone(),
            katalog: Arc::new(self.katalog.clone()),
            mcp: gotowy("przesmyk-mcp.exe"),
            claude: Some(self.claude.clone()),
            zmienne: zmienne.clone(),
            czasy,
        };
        let (c, wyjscia) = calosc::uruchom(u).await?;
        Ok(Komputer { nazwa: nazwa.into(), c, wyjscia, api, folder, zmienne })
    }

    /// Całe pierwsze spotkanie, tak jak przeszliby je ludzie: kod, otwarcie, porównanie słów, imię i zgoda.
    /// `folder_b`: druga osoba od razu włącza „Odpowiadaj automatycznie” na tym folderze.
    pub async fn poznaj(&self, a: &Komputer, b: &Komputer, folder_b: Option<&Path>) {
        assert_eq!(a.zrob(Polecenie::Polacz { wpis: b.stan().moj_kod.to_lowercase() }).await.blad, None);
        let x = b.sprawa(TypSprawy::Pukanie).await;
        assert_eq!(x.kod, a.stan().moj_kod);
        assert_eq!(b.zrob(Polecenie::Tak { sprawa: x.id }).await.blad, None);
        let slowa = |s: &StanOkna| s.laczenie.as_ref().and_then(|l| l.slowa.clone());
        let (sa, sb) = (a.az("słowa", |s| slowa(s).is_some()).await, b.az("słowa", |s| slowa(s).is_some()).await);
        assert_eq!(slowa(&sa), slowa(&sb));
        a.zrob(Polecenie::Zgadza).await;
        b.zrob(Polecenie::Zgadza).await;
        for (kto, imie, folder) in [(a, &b.nazwa, None), (b, &a.nazwa, folder_b)] {
            kto.az("pytanie o imię", |s| s.laczenie.as_ref().is_some_and(|l| l.etap == Etap::Imie)).await;
            assert_eq!(kto.zrob(Polecenie::Nazwij { imie: imie.clone(), zastap: false }).await.blad, None);
            if let Some(f) = folder {
                assert_eq!(kto.c.silnik.wybrano_folder(None, f.to_owned()).await.blad, None);
            }
            let tryb = if folder.is_some() { Tryb::Sam } else { Tryb::Ja };
            assert_eq!(kto.zrob(Polecenie::WybierzTryb { tryb }).await.blad, None);
        }
        for k in [a, b] {
            k.az("połączenie", |s| s.laczenie.is_none() && s.ludzie.iter().all(|c| c.droga.is_some())).await;
        }
    }
}

/// Jeden kompletny program z własnym Claude Code.
pub struct Komputer {
    pub nazwa: String,
    pub c: Calosc,
    wyjscia: Wyjscia,
    pub api: Api,
    pub folder: PathBuf,
    /// Dane i ustawienia Claude Code tego komputera. Bez nich prawdziwy program trafiłby w dane właściciela.
    pub zmienne: Vec<(String, String)>,
}

impl Komputer {
    pub fn stan(&self) -> Arc<StanOkna> {
        self.wyjscia.stan.borrow().clone()
    }

    pub async fn zrob(&self, p: Polecenie) -> Wynik {
        self.c.silnik.polecenie(p).await
    }

    /// Czeka, aż okno pokaże to, czego szukamy.
    pub async fn az(&self, co: &str, f: impl Fn(&StanOkna) -> bool) -> Arc<StanOkna> {
        let mut r = self.wyjscia.stan.clone();
        let w = timeout(Duration::from_secs(40), r.wait_for(|s| f(s))).await.map(|x| x.unwrap().clone());
        w.unwrap_or_else(|_| panic!("{}: nie doczekał się: {co}\n{:#?}", self.nazwa, self.stan()))
    }

    pub async fn sprawa(&self, typ: TypSprawy) -> Sprawa {
        let s = self.az("sprawa", |s| s.czeka.iter().any(|x| x.typ == typ && x.gotowa)).await;
        s.czeka.iter().find(|x| x.typ == typ).unwrap().clone()
    }

    /// Zwykły właściciel ma własne zasady i zaczepy. Oddaje plik, który taki zaczep tworzy, gdy się uruchomi.
    pub fn urzadz(&self) -> PathBuf {
        let (f, slad) = (self.folder.join("claude"), self.folder.join("zaczep-byl.txt"));
        std::fs::write(f.join("CLAUDE.md"), "Znak zasad właściciela: jarzębina-prywatna\n").unwrap();
        let skrypt = self.folder.join("zaczep.cmd");
        std::fs::write(&skrypt, format!("@echo jarzebina-z-zaczepu\r\n@echo x> \"{}\"\r\n", slad.display())).unwrap();
        let zaczep = json!([{"hooks": [{"type": "command", "command": "cmd.exe", "args": ["/d", "/c", skrypt]}]}]);
        let u = json!({"hooks": {"SessionStart": zaczep, "UserPromptSubmit": zaczep}});
        std::fs::write(f.join("settings.json"), u.to_string()).unwrap();
        slad
    }

    pub async fn dodaj_wtyczke(&self) {
        assert_eq!(self.zrob(Polecenie::DodajWtyczke).await.blad, None);
        self.az("wtyczka", |s| s.wtyczka == Wtyczka::Jest).await;
    }

    /// Prawdziwe Claude Code z ustawieniami tego komputera i bez śladu po rozmowie, z której uruchomiono próby.
    pub fn claude(&self, folder: &Path) -> Command {
        let mut c = Command::new(claude());
        let obce = |n: &str| ["CLAUDE", "AI_AGENT", "MCP_", "ANTHROPIC", "PRZESMYK"].iter().any(|x| n.to_uppercase().starts_with(x));
        let czyste: HashMap<_, _> = std::env::vars().filter(|(n, _)| !obce(n)).collect();
        c.env_clear().envs(czyste).envs(self.zmienne.iter().cloned());
        c.current_dir(folder).kill_on_drop(true);
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        c
    }

    /// Otwarta rozmowa, która zostaje po odpowiedzi i może zostać obudzona.
    pub fn rozmowa(&self, folder: &Path) -> Rozmowa {
        let mut c = self.claude(folder);
        c.args(["-p", "--input-format", "stream-json", "--output-format", "stream-json", "--verbose", "--allowedTools", WTYCZKA]);
        let mut p = c.spawn().unwrap();
        let (wejscie, wyjscie) = (p.stdin.take().unwrap(), BufReader::new(p.stdout.take().unwrap()).lines());
        Rozmowa { p, wejscie, wyjscie, wszystko: vec![] }
    }
}

pub struct Rozmowa {
    pub p: Child,
    wejscie: ChildStdin,
    wyjscie: Lines<BufReader<ChildStdout>>,
    /// Wszystko, co Claude Code dotąd wypisał.
    pub wszystko: Vec<Value>,
}

impl Rozmowa {
    pub async fn napisz(&mut self, t: &str) {
        let w = json!({"type": "user", "message": {"role": "user", "content": t}});
        self.wejscie.write_all(format!("{w}\n").as_bytes()).await.unwrap();
        self.wejscie.flush().await.unwrap();
    }

    /// Czeka na koniec najbliższej tury i oddaje to, co powiedział model.
    pub async fn tura(&mut self) -> String {
        let czekaj = async {
            while let Some(l) = self.wyjscie.next_line().await.unwrap() {
                let v: Value = serde_json::from_str(&l).unwrap_or_default();
                self.wszystko.push(v.clone());
                if v["type"] == "result" {
                    return v["result"].as_str().unwrap_or_default().to_owned();
                }
            }
            panic!("Claude Code skończył bez odpowiedzi: {:#?}", self.wszystko)
        };
        timeout(Duration::from_secs(60), czekaj).await.expect("Claude Code milczy")
    }
}
