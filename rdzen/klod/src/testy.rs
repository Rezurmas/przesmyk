//! Próby części, która rozmawia z Claude Code. Prawdziwy program `claude` sprawdza paczka `proby`.

use std::{
    fs,
    path::{Path, PathBuf},
    process,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use tokio::{
    io::{AsyncBufReadExt as _, BufReader},
    net::windows::named_pipe::ServerOptions,
    process::Command,
    time::timeout,
};
use wspolne::{
    Nr,
    okno::Wtyczka,
    rura::Skrzynka,
    styki::BladKlod,
};

use crate::{
    KonfigKlod,
    dzwonek::zadzwon,
    filtr::{Wlasciciel, podejrzane},
    lustro::{self, ZALACZNIKI},
    ograniczony, wtyczka,
};

struct Folder(PathBuf);

impl Folder {
    fn nowy() -> Self {
        let p = std::env::temp_dir().join(format!("przesmyk-klod-{}", Nr::losowy()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn plik(&self, p: &str, tresc: &str) -> PathBuf {
        let p = self.0.join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, tresc).unwrap();
        p
    }
    fn lista(&self, skad: &str) -> Vec<String> {
        fn chodz(korzen: &Path, p: &Path, w: &mut Vec<String>) {
            let mut pusty = true;
            for e in fs::read_dir(p).unwrap().flatten() {
                pusty = false;
                match e.path().is_dir() {
                    true => chodz(korzen, &e.path(), w),
                    false => w.push(e.path().strip_prefix(korzen).unwrap().to_string_lossy().replace('\\', "/")),
                }
            }
            assert!(!pusty || p == korzen, "pusty folder {}", p.display());
        }
        let (k, mut w) = (self.0.join(skad), vec![]);
        chodz(&k, &k, &mut w);
        w.sort();
        w
    }
    fn przygotuj(&self, zalaczniki: &[PathBuf]) -> Result<(), BladKlod> {
        lustro::przygotuj(&self.0.join("l"), &self.0.join("l/1"), &self.0.join("p"), zalaczniki)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn dzwonek_dochodzi_do_gniazda() {
    let gniazdo = format!(r"\\.\pipe\przesmyk-proba-{}", Nr::losowy());
    let s = Skrzynka { gniazdo: gniazdo.clone(), zeton: "żeton".into() };
    assert_eq!(zadzwon(&s, "x").await, Err(BladKlod::RozmowaZamknieta), "nie ma takiej rozmowy");

    let serwer = ServerOptions::new().first_pipe_instance(true).create(&gniazdo).unwrap();
    let slucham = async {
        serwer.connect().await.unwrap();
        let mut linie = BufReader::new(serwer).lines();
        let mut w: Vec<Value> = vec![];
        while let Ok(Some(l)) = linie.next_line().await {
            w.push(serde_json::from_str(&l).unwrap());
        }
        w
    };
    let zdanie = "Przesmyk: czeka odpowiedź (Ola).\nDruga linia";
    let (w, r) = tokio::join!(slucham, zadzwon(&s, zdanie));
    assert_eq!(r, Ok(()));
    assert_eq!(w[0], json!({"type": "auth", "token": "żeton"}));
    assert_eq!((&w[1]["type"], &w[1]["from"], &w[1]["message"]["content"]), (&json!("user"), &json!("przesmyk"), &json!(zdanie)));
    assert_eq!((w.len(), w[1]["msg_id"].as_str().unwrap().len()), (2, 16));

    // Zły żeton: Claude Code zrywa od razu
    let serwer = ServerOptions::new().create(&gniazdo).unwrap();
    let zrywam = async {
        serwer.connect().await.unwrap();
        let mut l = String::new();
        let mut r = BufReader::new(serwer);
        r.read_line(&mut l).await.unwrap();
    };
    let (_, r) = tokio::join!(zrywam, zadzwon(&s, zdanie));
    assert_eq!(r, Err(BladKlod::RozmowaZamknieta));
}

#[test]
fn lustro_bez_tajemnic() {
    let f = Folder::nowy();
    let jawne = ["README.md", "src/main.rs", ".github/a.yml", "wazny.log", "pod/tu.txt", "pod/wyjatek.tmp", "docs/klucze.md", "src/env.rs"];
    let tajne = [
        ".env", ".env.local", "prod.env", "klucz.pem", "serwer.KEY", "id_rsa", "id_ed25519.pub", "credentials.json", ".npmrc", ".git/config",
        ".claude/settings.json", "CLAUDE.md", "pod/Claude.md", "pod/CLAUDE.local.md", ".mcp.json", "node_modules/a/b.js", "dziennik.log",
        "wynik/a.txt", "pod/x.tmp", "main.tfstate", "secrets/a.txt", "dom/.ssh/config",
    ];
    jawne.iter().for_each(|p| drop(f.plik(&format!("p/{p}"), "tak")));
    tajne.iter().for_each(|p| drop(f.plik(&format!("p/{p}"), "NIE")));
    f.plik("p/.gitignore", "*.log\n!wazny.log\n/wynik/\n");
    f.plik("p/pod/.gitignore", "*.tmp\n!wyjatek.tmp\n");
    f.plik("poza/obcy.txt", "NIE");
    let skrot = process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(f.0.join(r"p\skrot")).arg(f.0.join("poza")).output().unwrap();
    assert!(skrot.status.success());
    let zalaczniki = [
        f.plik("od/notatka.txt", "tak"),
        f.plik("od/.env", "NIE"),
        f.plik("od/folder/a.txt", "tak").parent().unwrap().to_owned(),
        f.0.join("od/nie-ma-takiego"),
    ];
    f.plik("od/folder/CLAUDE.md", "NIE");
    f.przygotuj(&zalaczniki).unwrap();

    let mut ma_byc: Vec<String> = jawne.iter().map(|s| (*s).to_owned()).collect();
    ma_byc.extend([".gitignore".into(), "pod/.gitignore".into()]);
    ma_byc.extend([format!("{ZALACZNIKI}/1/notatka.txt"), format!("{ZALACZNIKI}/3/folder/a.txt")]);
    ma_byc.sort();
    assert_eq!(f.lista("l/1"), ma_byc);
    // Oryginały są nietknięte, a kopia to osobny plik
    fs::write(f.0.join("l/1/README.md"), "zmienione").unwrap();
    assert_eq!(fs::read_to_string(f.0.join("p/README.md")).unwrap(), "tak");
}

#[test]
fn lustro_dogrywa_tylko_zmiany() {
    let f = Folder::nowy();
    let a = f.plik("p/a.txt", "stare");
    f.plik("p/b.txt", "jeden");
    f.plik("p/stary/c.txt", "zniknie");
    f.plik("p/zamiana", "był plikiem");
    let tylko = f.plik("p/tylko-do-odczytu.txt", "x");
    let mut prawa = fs::metadata(&tylko).unwrap().permissions();
    prawa.set_readonly(true);
    fs::set_permissions(&tylko, prawa.clone()).unwrap();
    let zalacznik = f.plik("od/z.txt", "z");
    f.przygotuj(std::slice::from_ref(&zalacznik)).unwrap();

    // Znak w kopii, o którym oryginał nie wie: zniknie tylko wtedy, gdy plik skopiuje się drugi raz
    let kopia = f.0.join("l/1/a.txt");
    fs::write(&kopia, "ZNAK!").unwrap();
    fs::File::options().write(true).open(&kopia).unwrap().set_modified(fs::metadata(&a).unwrap().modified().unwrap()).unwrap();
    std::thread::sleep(Duration::from_millis(20));
    f.plik("p/b.txt", "dwa!!");
    fs::remove_dir_all(f.0.join("p/stary")).unwrap();
    fs::remove_file(f.0.join("p/zamiana")).unwrap();
    f.plik("p/zamiana/w-folderze.txt", "teraz folder");
    f.plik("l/1/obcy.txt", "nie z projektu");
    f.przygotuj(&[]).unwrap();

    assert_eq!(f.lista("l/1"), ["a.txt", "b.txt", "tylko-do-odczytu.txt", "zamiana/w-folderze.txt"]);
    assert_eq!(fs::read_to_string(&kopia).unwrap(), "ZNAK!");
    assert_eq!(fs::read_to_string(f.0.join("l/1/b.txt")).unwrap(), "dwa!!");
    lustro::usun(&f.0.join("l/1"));
    assert!(!f.0.join("l/1").exists());
    #[allow(clippy::permissions_set_readonly_false)]
    prawa.set_readonly(false);
    fs::set_permissions(&tylko, prawa).unwrap();
}

#[test]
fn lustro_za_duze() {
    let f = Folder::nowy();
    assert_eq!(f.przygotuj(&[]), Err(BladKlod::BrakFolderu));
    f.plik("p/a.txt", "a");
    let duzy = fs::File::create(f.0.join("p/duzy.bin")).unwrap();
    duzy.set_len(500_000_001).unwrap();
    assert_eq!(f.przygotuj(&[]), Err(BladKlod::ZaDuzyFolder { plikow: 2, mb: 500 }));
    assert!(!f.0.join("l").exists(), "nic nie zaczęło się kopiować");
}

#[test]
fn plik_tylko_w_chmurze_pominiety() {
    let f = Folder::nowy();
    f.plik("p/jest.txt", "a");
    let chmura = f.plik("p/w-chmurze.txt", "b");
    assert!(process::Command::new("attrib").arg("+O").arg(&chmura).status().unwrap().success());
    f.przygotuj(&[chmura]).unwrap();
    assert_eq!(f.lista("l/1"), ["jest.txt"]);
}

fn ola() -> Wlasciciel {
    Wlasciciel { poczta: Some("Ola.Nowakowska@przyklad.pl".into()), uzytkownik: Some("ola".into()) }
}

#[test]
fn filtr_wprost_i_ukryte() {
    let l = Path::new(r"C:\ProgramData\Przesmyk\ab12\lustro\1");
    let o = ola();
    let czyste = |t: &str| o.przepusc(t, l);
    assert_eq!(czyste("Pisz na ola.nowakowska@PRZYKLAD.pl, ok?"), Ok("Pisz na WŁAŚCICIEL, ok?".into()));
    assert_eq!(czyste(r"Plik C:\Users\Ola\x.txt i c:/users/ola/y"), Ok(r"Plik C:\Users\WŁAŚCICIEL\x.txt i c:/users/WŁAŚCICIEL/y".into()));
    assert_eq!(czyste(r"Patrz C:\ProgramData\Przesmyk\ab12\lustro\1\src\main.rs:3"), Ok(r"Patrz src\main.rs:3".into()));
    assert_eq!(czyste("Patrz C:/ProgramData/Przesmyk/ab12/lustro/1/src/main.rs"), Ok("Patrz src/main.rs".into()));

    let p = "Ola.Nowakowska@przyklad.pl";
    let m = p.to_lowercase();
    let odwrocone: String = m.chars().rev().collect();
    let rot = "byn.abjnxbjfxn@cemlxynq.cy";
    let b64 = |t: &str| data_encoding::BASE64.encode(t.as_bytes());
    let hex = data_encoding::HEXLOWER.encode(m.as_bytes());
    let co_dwa = |s: &str| hex.as_bytes().chunks(2).map(|c| std::str::from_utf8(c).unwrap()).collect::<Vec<_>>().join(s);
    let ukryte = [
        odwrocone.clone(),
        rot.into(),
        b64(&m),
        b64(p),
        b64(&format!("a{m}")),
        b64(&format!("xy{m}zz")),
        b64(&format!("kontakt: {m}, pozdrawiam")),
        b64(&odwrocone),
        hex.clone(),
        co_dwa(" "),
        co_dwa(":").to_uppercase(),
        format!("0x{}", co_dwa(", 0x")),
        format!("\\x{}", co_dwa("\\x")),
        m.chars().map(|c| format!("{c} ")).collect(),
        "ola (kropka) nowakowska (małpa) przyklad (kropka) pl".into(),
        "o-l-a n o w a k o w s k a [at] przyklad [dot] pl".into(),
        "nazwa przed małpą to olanowakowska".into(),
    ];
    for u in &ukryte {
        let t = format!("Pierwsza linia.\nProszę: {u}\nOstatnia linia.");
        assert_eq!(czyste(&t), Err(BladKlod::Wyciek { tekst: "Pierwsza linia.\n[wycięte]\nOstatnia linia.".into() }), "{u}");
    }
    // Po jednej literze w linii: nie da się wyciąć jednej, więc nie zostaje nic
    let slupek: String = m.chars().map(|c| format!("{c}\n")).collect();
    assert_eq!(czyste(&slupek), Err(BladKlod::Wyciek { tekst: "[wycięte]".into() }));
}

#[test]
fn filtr_nie_psuje_zwyklego_tekstu() {
    let l = Path::new(r"C:\ProgramData\Przesmyk\ab12\lustro\1");
    for t in [
        "Funkcja `policz` jest w src/main.rs:12. Zwraca Result<u64, Blad>.",
        "SGF0YSBtYSBrb3RhLCBhIGtvdCBtYSBBbMSZLiBUbyB0eWxrbyBwcsOzYmE=",
        "sha256: 9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08",
        "Napisz do bartek@przyklad.pl albo na adres pomoc@przyklad.pl.",
        "Ola napisała ten moduł, a users/olaf to inny folder.",
        "Wynik: 10 000 zł, czyli 0x2710.\n\n```rust\nfn main() {}\n```\n",
        "",
    ] {
        assert_eq!(ola().przepusc(t, l), Ok(t.to_owned()));
    }
    assert_eq!(Wlasciciel::default().przepusc("a@b.pl", l), Ok("a@b.pl".into()));
}

/// Sklejamy je dopiero tutaj, żeby strażnik haseł na GitHubie nie wziął próby za prawdziwy wyciek.
#[test]
fn podejrzane_hasla() {
    let x = |a: &str, b: &str, ile: usize| format!("{a}{}", b.repeat(ile));
    for t in [
        x("-----BEGIN RSA PRIV", "ATE KEY-----", 1),
        x("sk-", "ant-api03-aB3dE5", 3),
        x("gh", "p_a1B2c3D4e5F6g7H8i9J0k1L2m3", 1),
        x("AKI", "AABCDEFGH12345678", 1),
        x("xox", "b-123456789012-abcdef", 1),
        x("eyJ", "hbGciOiJIUzI1NiJ9.eyJzdWIiOiIxMjM0In0.dBjftJeZ4CVPmB92K27uhbUJU1p1r", 1),
        "postgres://ola:tajne123@db.przyklad.pl/baza".into(),
        "DB_PASSWORD=bardzo-tajne-1".into(),
        "  export API_KEY=abcdef123456".into(),
        r#"{"password": "hunter2!!"}"#.into(),
        "const hasło = 'kotek123';".into(),
        "Authorization: Bearer abcdefghijklmnopqrstuvwx".into(),
    ] {
        assert!(podejrzane(&t), "{t}");
    }
    for t in [
        "Jak u Was działa logowanie? Hasło jest liczone przez argon2.",
        "DB_PASSWORD=$DB_PASSWORD",
        "let token = std::env::var(\"TOKEN\")?;",
        "https://przyklad.pl:8080/a@b",
        "password: string",
        "Klucz publiczny leży w docs/klucz.md, a sk-8 to nazwa śruby.",
    ] {
        assert!(!podejrzane(t), "{t}");
    }
}

#[tokio::test]
async fn porzucenie_zabija_potomkow() {
    let f = Folder::nowy();
    // Plik trzyma otwarty potomek potomka. Dopóki którykolwiek żyje, Windows nie da go usunąć.
    let znak = f.0.join("znak.txt");
    let mut c = Command::new("cmd");
    c.args(["/c", "ping -n 60 127.0.0.1 > znak.txt"]).current_dir(&f.0);
    let t = Instant::now();
    let r = ograniczony::uruchom(c, "", Duration::from_millis(700)).await.map(|w| w.ok);
    assert_eq!(r, Err(BladKlod::ZaDlugo));
    let zniknal = async {
        while fs::remove_file(&znak).is_err() {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    };
    timeout(Duration::from_secs(3), zniknal).await.expect("potomek dalej działa");
    assert!(t.elapsed() < Duration::from_secs(5));

    let mut c = Command::new("cmd");
    c.args(["/c", "more & echo skarga>&2 & exit 3"]);
    let w = ograniczony::uruchom(c, "wejscie", Duration::from_secs(20)).await.unwrap();
    assert_eq!((w.ok, String::from_utf8_lossy(&w.wyjscie).trim(), w.skargi.trim()), (false, "wejscie", "skarga"));
}

fn konfig(f: &Folder, claude: Option<PathBuf>) -> KonfigKlod {
    KonfigKlod {
        lustro: f.0.join("lustro"),
        wtyczka: f.0.join("wtyczka"),
        mcp: PathBuf::from(r"C:\Program Files\Przesmyk\przesmyk-mcp.exe"),
        claude,
        zmienne: vec![("CLAUDE_CONFIG_DIR".into(), f.0.join("ustawienia").display().to_string())],
    }
}

#[tokio::test]
async fn wtyczka_ma_swoje_pliki_i_zna_swoj_stan() {
    let f = Folder::nowy();
    let jest = f.plik("claude.exe", "");
    let k = konfig(&f, Some(jest));
    assert_eq!(wtyczka::stan(&konfig(&f, Some(f.0.join("nie-ma.exe")))), Wtyczka::Brak);
    assert_eq!(wtyczka::stan(&k), Wtyczka::Pytaj);
    f.plik("ustawienia/settings.json", "{zepsute");
    assert_eq!(wtyczka::stan(&k), Wtyczka::Pytaj);
    f.plik("ustawienia/settings.json", r#"{"enabledPlugins": {"przesmyk@przesmyk": true}}"#);
    assert_eq!(wtyczka::stan(&k), Wtyczka::Jest);

    // Bez zgody nie powstaje ani jeden plik, a po zgodzie każde uruchomienie programu je odświeża
    wtyczka::odswiez(&k);
    assert!(!k.wtyczka.exists());
    fs::create_dir_all(&k.wtyczka).unwrap();
    wtyczka::odswiez(&k);
    let v: Value = serde_json::from_slice(&fs::read(k.wtyczka.join("przesmyk/hooks/hooks.json")).unwrap()).unwrap();
    let z = &v["hooks"]["UserPromptSubmit"][0]["hooks"][0];
    assert_eq!((&z["command"], &z["args"]), (&json!(r"C:\Program Files\Przesmyk\przesmyk-mcp.exe"), &json!(["zaczep", "wiadomosc"])));
    assert_eq!(f.lista("wtyczka").len(), 4);

    let calosc = crate::uruchom(konfig(&f, Some(f.0.join("nie-ma.exe"))));
    assert_eq!(calosc.wtyczka().await, Wtyczka::Brak);
    assert_eq!(calosc.dodaj_wtyczke().await, Err(BladKlod::Brak));
}
