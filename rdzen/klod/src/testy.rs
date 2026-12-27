//! Próby części, która rozmawia z Claude Code. Prawdziwy program `claude` sprawdza paczka `proby`.

use std::{
    fs,
    path::{Path, PathBuf},
    process,
    sync::Arc,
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
    styki::{BladKlod, Klod, Zadanie},
};

use crate::{
    KonfigKlod,
    dzwonek::zadzwon,
    filtr::Wlasciciel,
    hasla::podejrzane,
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
fn lustro_bez_znanych_plikow_z_haslami() {
    let f = Folder::nowy();
    let jawne = [
        "app.js", "compose.rs", "application.rs", "docs/docker-compose.md", "docs/appsettings.md", "database.rs", "composer.json", "db/schema.sql",
        "config.json", "src/credentials/mod.rs.txt",
    ];
    let tajne = [
        "docker-compose.yml", "docker-compose.override.yaml", "pod/compose.yml", "compose.prod.yaml", "appsettings.json", "appsettings.Development.json",
        "application.yml", "src/main/resources/application-prod.yaml", "application.properties", "local.settings.json", "config/database.yml",
        "AuthKey_AB12.p8", "dane.sqlite", "dane.sqlite3", "dane.db", "dane.db-wal", "dane.sqlite-journal", "credentials/baza.txt", ".credentials/x",
        "kubeconfig", "dom/.pgpass", "pgpass.conf", ".dockerconfigjson", "auth.json", ".s3cfg", ".my.cnf", "web.config", "wp-config-local.php",
        "sklep-firebase-adminsdk-ab12.json", "rclone.conf", "local.properties", "serwer.keytab", "secret.yaml",
    ];
    jawne.iter().filter(|p| !p.contains("credentials/")).for_each(|p| drop(f.plik(&format!("p/{p}"), "tak")));
    tajne.iter().for_each(|p| drop(f.plik(&format!("p/{p}"), "NIE")));
    f.przygotuj(&[]).unwrap();
    let mut ma_byc: Vec<_> = jawne.iter().filter(|p| !p.contains("credentials/")).map(|p| (*p).to_owned()).collect();
    ma_byc.sort();
    assert_eq!(f.lista("l/1"), ma_byc);
}

#[test]
fn lustro_bez_plikow_z_kluczem_w_srodku() {
    let f = Folder::nowy();
    let x = |a: &str, b: &str| format!("{a}{b}");
    let (tresc, klucz) = ("MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQC7", x("-----BEGIN PRIV", "ATE KEY-----"));
    let zeton = x("gh", "p_a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8");
    let tajne = [
        ("klucz.txt", format!("{klucz}\n{tresc}\n")),
        ("konto.json", format!(r#"{{"private_key": "{klucz}\n{tresc}"}}"#)),
        ("skrypt.sh", format!("# zażółć\ncurl -H \"Authorization: token {zeton}\"\n")),
        ("aws.py", x("k = 'AKI", "AABCDEFGH12345678'")),
        ("npm.txt", x("np", "m_a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8")),
        ("azure.cs", x("var s = \"AccountName=a;Account", "Key=aBcD1234eFgH5678iJkL9012mNoP3456qRsT7890uVwX==\";")),
        ("ai.ts", x("const k = 's", "k-ant-api03-aB3dE5aB3dE5aB3dE5aB3dE5'")),
        ("pod/zalacznik.txt", zeton.clone()),
    ];
    // Szerokie wzory z filtra odpowiedzi po cichu wycinałyby zwykły kod
    let jawne = [
        ("styl.css", ".sk-folding-cube-animation-wrapper { color: red }".to_owned()),
        ("login.ts", "const password = getPassword(); // token: string".into()),
        ("pem.rs", format!("if t.starts_with(\"{klucz}\") {{ return Err(\"to klucz prywatny\") }}")),
        ("sklep.js", x("Stripe('pk_", "live_a1B2c3D4e5F6g7H8i9J0')")),
        ("obraz.bin", format!("\0\0{zeton}")),
        ("proba.yml", "POSTGRES_PASSWORD: proba123".into()),
    ];
    for (n, t) in tajne.iter().chain(&jawne) {
        f.plik(&format!("p/{n}"), t);
    }
    let zalacznik = f.plik("od/zeton.txt", &zeton);
    f.przygotuj(&[zalacznik]).unwrap();
    let mut ma_byc: Vec<_> = jawne.iter().map(|(n, _)| (*n).to_owned()).collect();
    ma_byc.sort();
    assert_eq!(f.lista("l/1"), ma_byc);

    // Klucz dopisany później zabiera z lustra także starą kopię
    f.plik("p/login.ts", &format!("const k = '{zeton}'"));
    f.przygotuj(&[]).unwrap();
    ma_byc.retain(|n| n != "login.ts");
    assert_eq!(f.lista("l/1"), ma_byc);
}

fn skrot(gdzie: &Path, dokad: &Path) {
    let w = process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(gdzie).arg(dokad).output().unwrap();
    assert!(w.status.success());
}

/// Kto pierwszy założy dowiązanie pod nazwą lustra, nie skieruje tam ani kopii, ani kasowania.
#[test]
fn lustro_nie_idzie_za_dowiazaniem() {
    let f = Folder::nowy();
    f.plik("p/a.txt", "a");
    f.plik("cudze/1/wazne.txt", "x");
    skrot(&f.0.join("l"), &f.0.join("cudze"));
    assert!(matches!(f.przygotuj(&[]), Err(BladKlod::Inny(_))));
    lustro::usun(&f.0.join("l/1"));
    assert_eq!(f.lista("cudze"), ["1/wazne.txt"]);
}

/// Do 0.1.1 lustro leżało w `Przesmyk\<skrót>\lustro`, a teraz w `Przesmyk-<skrót>`.
#[tokio::test]
async fn stare_lustro_znika_po_aktualizacji() {
    let f = Folder::nowy();
    let nasz = "0123456789abcdef";
    f.plik("poza/wazne.txt", "x");
    f.plik(&format!("Przesmyk/{nasz}/lustro/1/kopia.txt"), "x");
    skrot(&f.0.join(format!(r"Przesmyk\{nasz}\lustro\1\skrot")), &f.0.join("poza"));
    f.plik("Przesmyk/fedcba9876543210/lustro/1/innej-osoby.txt", "x");
    let poczekaj = async |p: PathBuf| {
        let t = Instant::now();
        while p.exists() && t.elapsed() < Duration::from_secs(5) {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        !p.exists()
    };
    let start = |lustro: &str| drop(crate::uruchom(KonfigKlod { lustro: f.0.join(lustro), ..konfig(&f, None) }));

    start(&format!("Przesmyk-{nasz}"));
    assert!(poczekaj(f.0.join("Przesmyk").join(nasz)).await, "stare lustro zostało");
    assert_eq!(f.lista("Przesmyk"), ["fedcba9876543210/lustro/1/innej-osoby.txt"]);
    assert_eq!(f.lista("poza"), ["wazne.txt"]);

    start("Przesmyk-fedcba9876543210");
    assert!(poczekaj(f.0.join("Przesmyk")).await, "pusty folder nadrzędny też znika");

    // Osobny profil sprząta tylko po sobie, a dowiązanie na żadnym poziomie nie prowadzi dalej
    f.plik(&format!("Przesmyk-proba/{nasz}/lustro/1/a.txt"), "x");
    f.plik(&format!("cel/{nasz}/lustro/1/a.txt"), "x");
    skrot(&f.0.join("Przesmyk"), &f.0.join("cel"));
    fs::create_dir_all(f.0.join("Przesmyk-drugi")).unwrap();
    skrot(&f.0.join(format!(r"Przesmyk-drugi\{nasz}")), &f.0.join("cel").join(nasz));
    start(&format!("Przesmyk-{nasz}"));
    start(&format!("Przesmyk-drugi-{nasz}"));
    start(&format!("Przesmyk-proba-{nasz}"));
    assert!(poczekaj(f.0.join("Przesmyk-proba")).await);
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(f.lista("cel").len(), 1);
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

/// Nazwa konta bywa częścią adresu. Jej wycięcie nie może zasłonić ukrytej reszty.
#[test]
fn nazwa_konta_nie_zaslania_ukrytego_adresu() {
    let o = Wlasciciel { poczta: Some("ola.nowakowska@przyklad.pl".into()), uzytkownik: Some("nowakowska".into()) };
    let czyste = |t: &str| o.przepusc(t, Path::new(r"C:\ProgramData\Przesmyk-ab12\1"));
    let ukryty = "Autorem jest Nowakowska.\nola (kropka) nowakowska (małpa) przyklad (kropka) pl";
    assert_eq!(czyste(ukryty), Err(BladKlod::Wyciek { tekst: "Autorem jest WŁAŚCICIEL.\n[wycięte]".into() }));
    assert_eq!(czyste("Autorem jest Nowakowska."), Ok("Autorem jest WŁAŚCICIEL.".into()));
}

/// Tak hasła wyglądają w plikach projektu i tak cytuje je Claude.
#[test]
fn podejrzane_kazdy_zapis_hasla() {
    let x = |a: &str, b: &str, ile: usize| format!("{a}{}", b.repeat(ile));
    let mut przeszly = vec![];
    for t in [
        "POSTGRES_PASSWORD: kotek12345".to_owned(),
        "environment:\n  POSTGRES_PASSWORD: tajnehaslo\n  TZ: UTC".into(),
        "    - POSTGRES_PASSWORD=kotek12345".into(),
        "Baza startuje z `POSTGRES_PASSWORD=kotek12345`.".into(),
        "Ustaw DB_PASSWORD=postgres i uruchom.".into(),
        "- `DB_PASSWORD`: `kotek12345`".into(),
        "**Hasło:** kotek12345".into(),
        "| DB_PASSWORD | kotek12345 |".into(),
        "spring.datasource.password=kotek12345".into(),
        "spring.datasource.password=tajne".into(),
        "password=tajnehaslo".into(),
        "password: kotek12345".into(),
        "user: ola, pass: kotek12345".into(),
        "password = kotek12345;".into(),
        "Server=db;Database=sklep;User Id=sa;Password=kotek;Encrypt=true".into(),
        "Password=kotek;Server=db".into(),
        "Server=db;Pwd=Kotek!Burek;".into(),
        "<password>kotek</password>".into(),
        "<ns:dbPassword>kotek12345</ns:dbPassword>".into(),
        r#"<add key="Password" value="kotek"/>"#.into(),
        "- name: DB_PASSWORD\n  value: kotek12345".into(),
        r#"{\"password\": \"kotek12345\"}"#.into(),
        "Hasło do bazy to kotek12345.".into(),
        "Hasło do bazy to kotek".into(),
        "hasło do bazy: `kotek12345`".into(),
        "Hasło do bazy brzmi „kotek”.".into(),
        "Hasłem do panelu jest kotek12345".into(),
        "The database password is kotek12345.".into(),
        "Klucz API to a1b2c3d4e5f6".into(),
        "API key: a1b2c3d4e5f6".into(),
        "mysql --password kotek12345 sklep".into(),
        "https://przyklad.pl/?token=a1b2c3d4e5&strona=2".into(),
        "PASSWORD=\nAPI_KEY=a1b2c3d4e5".into(),
        "DB_PASSWORD=Kot(ek1".into(),
        "redis://:tajne123@cache:6379".into(),
        "Authorization: Basic b2xhOnRham5lMTIz".into(),
        "JWT_SECRET=bardzo-tajne".into(),
        "SECRET_KEY_BASE: a1b2c3d4e5f6a7b8".into(),
        "ENV MYSQL_ROOT_PASSWORD=sekretny".into(),
        "$env:DB_PASSWORD = \"kotek12345\"".into(),
        "db.password: kotek12345".into(),
        "W pliku jest `password: kotek12345`, a użytkownik to ola.".into(),
        "PASSWORD: 12345678".into(),
        "Hasło: Kot3k!".into(),
        "password = \"kotek burek 7\"\npwd='tajne1'".into(),
        "| Hasło | `kotek12345` |".into(),
        "Login: ola\nHasło:\n`kotek12345`".into(),
        "Hasło administratora: kotek12345".into(),
        "Hasło dla konta ola to `kotek`.".into(),
        "The secret key is a1b2c3d4e5f6a7b8c9".into(),
        "requirepass kotek12345\nmasterauth: x\nredis.password=kotek".into(),
        x("AWS_SECRET_ACCESS_KEY=/", "aB3dE5gH7jK9mN1pQ3sT5vW7yZ2bC4eF6hJ8kL0", 1),
        x("API_KEY=f1234abc-12ab-4cde-8f01", "-abcdef123456", 1),
        x("np", "m_a1B2c3D4e5F6g7H8i9J0k1L2m3N4o5P6q7R8", 1),
        x("h", "f_aBcDeFgHiJkLmNoPqRsTuVwXyZaBcDeFgH", 1),
        x("S", "G.aBcDeFgHiJkLmNoPqRsTuV.wXyZ0123456789aBcDeFgHiJkLmNoPqRsTuVwXyZ012", 1),
        x("DefaultEndpointsProtocol=https;AccountName=sklep;Account", "Key=aBcD1234eFgH5678iJkL9012mNoP3456qRsT7890uVwX==", 1),
    ] {
        if !podejrzane(&t) {
            przeszly.push(t);
        }
    }
    assert!(przeszly.is_empty(), "przeszły: {przeszly:#?}");
}

#[test]
fn podejrzane_przepuszcza_zwykle_odpowiedzi() {
    let mut zatrzymane = vec![];
    for t in [
        "password = getPassword()",
        "password = hash_password(haslo, 12)",
        "const password = input.value;",
        "this.password=password;",
        "self.token = token",
        "token: string",
        "password: str",
        "def zaloguj(login: str, password: str=None):",
        "password: Option<String>,",
        "password: VARCHAR(255) NOT NULL",
        "token: [u8; 32]",
        "token: CancellationToken",
        "hasło: puste",
        "Hasło: ustawiane w panelu",
        "token count: 123456",
        "token_count: 123456",
        "tokens: 123456",
        "MAX_TOKENS: 128000",
        "MAX_TOKENS=128000",
        "PASSWORD_MIN_LENGTH=12345",
        "ACCESS_TOKEN_EXPIRE_MINUTES=100000",
        "TOKEN_URL=https://przyklad.pl/oauth2/token",
        "passwordField: input2024",
        "tokenizer: gpt2024",
        "token: 15min",
        "password hashing: argon2id",
        "Algorytm hasła to argon2id.",
        "token: sha256",
        "DB_PASSWORD=",
        "DB_PASSWORD=\nDB_HOST=localhost",
        "DB_PASSWORD=${DB_PASSWORD}",
        "password: ${{ secrets.DB_PASSWORD }}",
        "DB_PASSWORD=<twoje hasło>",
        "DB_PASSWORD=twoje_haslo",
        "API_KEY=your-api-key",
        "API_KEY=xxxxxxxxxxxx",
        "Password=${DB_PASS};Server=db",
        "SECRET_KEY = os.environ[\"SECRET_KEY\"]",
        "API_KEY = process.env.API_KEY",
        "api_key=os.getenv('API_KEY')",
        "| DB_PASSWORD | Hasło do bazy |",
        "- `API_KEY`: klucz do usługi",
        "<password>string</password>",
        "<label for=\"password\">Hasło</label>",
        "\"password\": \"Hasło użytkownika\"",
        "password:\n  type: string\n  minLength: 8",
        "secret:\n  secretName: baza",
        "PASSWORD_FILE=/run/secrets/db_password",
        "POSTGRES_PASSWORD_FILE: /run/secrets/db1",
        "Hasło jest sprawdzane w src/auth2.rs:120.",
        "hasło: src/auth2.rs:120",
        "Hasło musi mieć 12 znaków, a token jest ważny 24h.",
        "The password for each user is hashed with bcrypt.",
        "Send the token to api2.przyklad.pl.",
        "Hasło do bazy bierze się ze zmiennej DB_PASSWORD, a nie z kodu.",
        "npm_config_registry i hf_hub_download_cache_directory to zwykłe nazwy.",
        "Funkcja `resetPassword` w kontrolerze wysyła list i czyści `resetToken`.",
        "Test zaliczony: pass: 120, fail: 3",
        "bypass: wersja2024",
        "Token jest zapisany w pliku src/sesja2.ts.",
        "Hasło trzeba podać w `config.yml`, a `password` to nazwa pola.",
        "const token = req.headers.authorization?.split(' ')[1];",
        "if (password !== confirmPassword) return;",
        "token = secrets.token_hex(32)",
        "fn haslo(slowo: &str) -> bool {",
        "- `password` (string): hasło użytkownika",
        "- `token`: string, wymagany",
        "type Login = { password: string; token?: string };",
        "password: z.string().min(8)",
        "The token is valid for 3600s and the password is required.",
        "Hasło to pierwsza rzecz, o którą pyta program.",
        "secret = Secret::new(config.secret)",
        "password=password, token=token",
        "SELECT password FROM users WHERE token = :token",
        "x-api-key: <klucz>",
        "let api_key = blake3::derive_key(KONTEKST, material);",
        "private key: docs/klucz2.md",
    ] {
        if podejrzane(t) {
            zatrzymane.push(t);
        }
    }
    assert!(zatrzymane.is_empty(), "zatrzymane: {zatrzymane:#?}");
}

/// Zwykłe odpowiedzi o projekcie, bez żadnego hasła. Człowiek nie powinien przy nich klikać.
#[test]
fn podejrzane_nie_przeszkadza_w_rozmowie() {
    let mut zatrzymane = vec![];
    for t in [
        "Hasło jest haszowane w `auth.py` funkcją bcrypt, a sól powstaje osobno dla każdego konta. Token sesji jest ważny 24 godziny.",
        "Logowanie sprawdza hasło w `src/login.ts:42`, a potem wydaje token JWT podpisany kluczem z zmiennej `JWT_SECRET`.",
        "Hasło do bazy jest czytane ze zmiennej `DB_PASSWORD`. Jeśli jej nie ma, program kończy się błędem.",
        "Pole `password` ma typ `varchar(255)`, bo hash argon2id ma około 97 znaków.",
        "Minimalna długość hasła to 12 znaków, w tym jedna cyfra i jeden znak specjalny.",
        "Klucz API trzeba wpisać w ustawieniach. Bez niego usługa odpowiada kodem 401.",
        "Token odświeżania jest trzymany w tabeli `refresh_tokens`, a zwykły token tylko w pamięci.",
        "Nie widzę tu pliku .env, więc nie wiem, jakie jest hasło. W `config.py` jest tylko nazwa zmiennej.",
        "Hasło, które wpisuje użytkownik, jest porównywane z hashem w linii 118, a wynik to `true` albo `false`.",
        "Funkcja `reset_password` wysyła list z linkiem. Link jest ważny 15 minut, a limit to 5 prób na godzinę.",
        "Zmiana hasła to osobny formularz: `views/password_change2.html`.",
        "Hasło jest wymagane, a login to adres e-mail.",
        "W testach używany jest token z `fixtures/token2.json`, czyli nieprawdziwy.",
        "Hasło „admin” jest odrzucane przez listę `common-passwords.txt`.",
        "Zmienna `DB_PASSWORD` ma wartość z pliku `.env`, a `DB_HOST` domyślnie `localhost`.",
        "Token jest generowany przez `secrets.token_urlsafe(32)` i zapisywany w kolumnie `api_token`.",
        "Klucz dostępu to nazwa kolumny w tabeli `klucze`, a nie prawdziwy klucz.",
        "Hasło musi mieć od 8 do 64 znaków. Sprawdza to klasa `PasswordValidator2` w pliku validators.py.",
        "Port to 5432, użytkownik to postgres, a hasło jest w menedżerze haseł.",
        "Aby zmienić hasło, uruchom `python manage.py changepassword ola`.",
        "Limit tokenów to 128000, a jedna odpowiedź ma najwyżej 8192 tokeny.",
        "Żeton rozmowy jest losowy i ma 128 bitów. Hasło nie jest nigdzie zapisywane w dzienniku.",
        "```python\ndef login(user, password):\n    row = db.get(user)\n    return bcrypt.checkpw(password.encode(), row.password_hash)\n```",
        "```python\nhashed_password = pwd_context.hash(password)\nuser.password = hashed_password\n```",
        "```ts\nconst token = jwt.sign({ id: user.id }, process.env.JWT_SECRET, { expiresIn: '15m' });\n```",
        "```yaml\nservices:\n  db:\n    image: postgres:16\n    environment:\n      POSTGRES_PASSWORD: ${DB_PASSWORD}\n```",
        "```rust\nlet token = headers.get(\"x-token\").and_then(|h| h.to_str().ok());\nif token.is_none() { return Err(Blad::BrakTokenu); }\n```",
        "```sql\nALTER TABLE users ADD COLUMN password_hash text NOT NULL;\nCREATE INDEX token_idx2 ON sessions (token);\n```",
        "The password is hashed with bcrypt (cost 12) before it is stored, and the token is kept only in memory.",
        "Passwords are never logged. The `password` field is removed in `logger.ts` before anything is written.",
        "The API key is read from the `STRIPE_KEY` environment variable, so there is no key in the repository.",
        "The access token is valid for 15 minutes and the refresh token is valid for 30 days.",
        "The password reset flow has three steps. First the user gets a token by e-mail, then the token is checked in `reset2.py`.",
        "The secret is mounted at `/run/secrets/db_password` and the file is read once at startup.",
        "The minimum password length is set to 12, and `MAX_TOKENS` is set to 128000 in `settings.py`.",
        "The password is set to expire after 90 days. You can change it with `passwd`.",
        "The token bucket is refilled every 100ms and the limit is 5000 requests.",
        "I can't see any password here. The connection string is built from `DB_USER`, `DB_PASSWORD` and `DB_HOST`.",
        "The `token` \"type\" column is either `access` or `refresh`, and the default is `access`.",
        "Send the token to `/api/v2/session` and the server returns the user profile.",
        "The secret key is generated on first run with `openssl rand -hex 32` and is never committed.",
        "Use the password \"strength\" helper from zxcvbn. A score below 3 is rejected.",
        "The password is compared in constant time, and the response is 401 when it doesn't match.",
        "The password column is `VARCHAR(255)` and the username column is `VARCHAR(64)`.",
        "Password validation is done by `validate_password` in `utils/security2.py`, line 40.",
        "| Zmienna | Opis |\n| --- | --- |\n| `DB_PASSWORD` | hasło do bazy, wymagane |\n| `JWT_SECRET` | klucz do podpisu, co najmniej 32 znaki |",
        "1. Skopiuj `.env.example` do `.env`.\n2. Ustaw `DB_PASSWORD` i `API_KEY`.\n3. Uruchom `docker compose up`.",
        "Test `test_login_wrong_password` sprawdza, że złe hasło daje 401, a po 5 próbach konto jest blokowane na 10 minut.",
        "Tryb haseł: 1. hasło jednorazowe, 2. passkey. Klucz prywatny passkeya nie opuszcza telefonu.",
        "Hasło `password` (domyślne w szablonie) jest zamieniane przy pierwszym uruchomieniu na losowe.",
        // Druga część zdania jest już o czymś innym
        "Hasło jest w menedżerze haseł, a port to 5432.",
        "Hasło jest wymagane, a login to admin1.",
        "Hasło jest puste, a użytkownik to `sklep2024`.",
        "The password is hashed and the port is 5432.",
        "The password is empty, and the user is `shop2024`.",
        "The token is in the header, and the port is 8080.",
        "Hasło, port i adres są w `config.yml`.",
        "W panelu podaj login, hasło, port: 5432 i nazwę bazy.",
        "The password reset timeout is set to 3600 seconds.",
        "`PASSWORD_RESET_TIMEOUT` is set to 259200.",
        "Zmienna PASSWORD_HASH_MEMORY ma wartość 65536.",
        "password = getpass.getpass()\nuser.password = hashed_password\nself.password = password",
        "Hasło „Zapomniałem” i przycisk „Wyślij” są w `login.html`.",
        "Wpisz hasło 'w cudzysłowie', gdy ma spację.",
    ] {
        if podejrzane(t) {
            zatrzymane.push(t);
        }
    }
    assert!(zatrzymane.is_empty(), "zatrzymane {}: {zatrzymane:#?}", zatrzymane.len());
}

/// Odpowiedź liczy wątek całego programu, więc wrogi tekst nie może go zatrzymać.
#[test]
fn podejrzane_nie_stoi_na_wrogim_tekscie() {
    let ile = 256 << 10;
    for (przed, wzor, po) in [
        ("a ", "password=xpassword=x", ""),
        ("a ", "password=x|", ""),
        ("a ", "password:x;", ""),
        ("a ", "password=x ", ""),
        ("ł ", "hasło=x|", ""),
        ("ł ", "hasło:x;", ""),
        ("ł ", "password=x|ł", ""),
        ("a ", "password is x ", ""),
        ("a password ", "to is ", ""),
        ("a", " password to", ""),
        ("a", " hasło,", ""),
        ("a", "-", "password=x "),
        ("a password=x", " ", "b"),
        ("a", "`password`", ""),
        ("a", "<password>x", ""),
        ("a", "a_password", ""),
        ("a", "name=password,value=x", ""),
    ] {
        let pol = if po.is_empty() { ile } else { ile / 2 };
        let t = [przed, &wzor.repeat(pol / wzor.len()), &po.repeat((ile - pol) / po.len().max(1))].concat();
        let start = Instant::now();
        assert!(!podejrzane(&t), "{wzor}");
        let trwalo = start.elapsed();
        assert!(trwalo < Duration::from_secs(10), "{trwalo:?}: {wzor}{po}");
    }
}

#[test]
fn podejrzane_dlugie_haslo() {
    let (losowe, litery) = ("aB3dE5gH7jK9".repeat(30), "zielonyslon".repeat(30));
    for t in [
        format!("JWT_SECRET={losowe}"),
        format!("token: '{losowe}',"),
        format!("Hasło do bazy to {losowe}."),
        format!("const password = \"{litery}\";"),
        format!("password={litery}"),
    ] {
        assert!(podejrzane(&t), "{t}");
    }
}

#[test]
fn podejrzane_haslo_w_zdaniu() {
    let mut przeszly = vec![];
    for t in [
        // Po haśle jest drugie „to”, „jest” albo „is”
        "Hasło to kotek12345, a login to admin.",
        "Hasło to kotek12345, a użytkownik to shop.",
        "Hasło to `kotek12345` i jest zapisane w pliku config.py.",
        "The password is hunter2 and the user is admin.",
        "The database password is `S3cretPass1` and it is stored in config.py.",
        "Klucz API to 9f8b7c6d5e4f3a2b1c0d, a region to eu.",
        // Drugie jest przed hasłem
        "Hasło które jest ustawione w bazie to kotek12345.",
        "The password to the database is hunter2.",
        "The password that is used here is hunter2.",
        "Hasło to jest kotek12345.",
        "Hasło do bazy\nto kotek12345",
        "Token dla usługi to a1b2c3d4e5, a port to 80.",
        // Hasło zaraz po słowie
        "Baza stoi na localhost:5432, użytkownik `sklep`, hasło `kotek12345`.",
        "user `shop`, password `S3cretPass1`",
        "Zaloguj się jako ola, hasło „Kotek!Burek”.",
        "log in with the password \"hunter2\"",
        "The password is set to `zielonyslon1`.",
        "`DB_PASSWORD` is set to `kotek12345`.",
        "Zmienna DB_PASSWORD ma wartość kotek12345.",
        "Hasło do bazy ma wartość `kotek12345`.",
        // Ustawienie ze spacjami, samo w linii
        "[baza]\npassword = zielonyslon\nport = 5432",
        "db_password = zielonyslon",
        "  export password = zielonyslon",
        "password = zielonyslon ; do bazy",
        "password=zielonyslon # do bazy",
    ] {
        if !podejrzane(t) {
            przeszly.push(t);
        }
    }
    assert!(przeszly.is_empty(), "przeszły: {przeszly:#?}");
}

/// Udawany `claude`: oddaje przygotowaną wersję, konto i odpowiedź, a każde pytanie o wersję zapisuje.
fn udawany(f: &Folder, wersja: &str, konto: &str) -> (Arc<dyn Klod>, PathBuf) {
    f.plik("wersja.txt", wersja);
    f.plik("konto.txt", konto);
    f.plik("odpowiedz.txt", r#"{"type":"result","subtype":"success","is_error":false,"result":"tak"}"#);
    f.plik("p/a.txt", "a");
    let program = f.plik(
        "claude.cmd",
        "@echo off\r\nif \"%~1\"==\"--version\" (echo x>>\"%~dp0ile.txt\" & type \"%~dp0wersja.txt\" & exit /b)\r\n\
         if \"%~1\"==\"auth\" (type \"%~dp0konto.txt\" & exit /b)\r\ntype \"%~dp0odpowiedz.txt\"\r\n",
    );
    (crate::uruchom(konfig(f, Some(program.clone()))), program)
}

fn zadanie(f: &Folder) -> Zadanie {
    Zadanie { osoba: 1, folder: f.0.join("p"), pytanie: "Jak?".into(), zalaczniki: vec![] }
}

const KONTO: &str = r#"{"loggedIn":true,"authMethod":"api_key","apiProvider":"firstParty"}"#;

#[tokio::test]
async fn stary_claude_nie_odpowiada() {
    let za_stary = Err(BladKlod::Inny("Claude Code na tym komputerze jest za stary. Trzeba go zaktualizować.".into()));
    let zdanie = "Claude Code na tym komputerze nie podał swojej wersji. Spróbuj za chwilę, a gdy to nie pomoże, uruchom go i sprawdź, czy działa.";
    let bez_wersji = Err(BladKlod::Inny(zdanie.into()));
    for (wersja, wynik) in [
        ("2.1.315 (Claude Code)\r\n", za_stary.clone()),
        ("1.9.999 (Claude Code)", za_stary.clone()),
        ("nie wiem", za_stary.clone()),
        ("2.1", za_stary.clone()),
        ("", bez_wersji.clone()),
        ("\r\n", bez_wersji.clone()),
        ("2.1.316 (Claude Code)\r\n", Ok("tak".to_owned())),
        ("2.2.0 (Claude Code)", Ok("tak".to_owned())),
        ("3.0.1", Ok("tak".to_owned())),
    ] {
        let f = Folder::nowy();
        let (k, _) = udawany(&f, wersja, KONTO);
        assert_eq!(k.odpowiedz(zadanie(&f)).await, wynik, "{wersja}");
        assert_eq!(f.0.join("lustro").exists(), wynik.is_ok(), "stary Claude nie dostaje nawet kopii folderu");
    }

    // Zajęty komputer to nie stary program
    let f = Folder::nowy();
    let wolny = f.plik("claude.cmd", "@ping -n 60 127.0.0.1 >nul\r\n");
    let r = ograniczony::sprawdz_wersje(&wolny, &[], Duration::from_millis(300)).await;
    assert_eq!(r.map(|()| String::new()), bez_wersji);

    // Drugie pytanie nie uruchamia programu tylko po wersję, a podmieniony program jest sprawdzany od nowa
    let f = Folder::nowy();
    let (k, program) = udawany(&f, "2.1.350 (Claude Code)", KONTO);
    let ile = || fs::read_to_string(f.0.join("ile.txt")).unwrap().lines().count();
    for _ in 0..2 {
        assert_eq!(k.odpowiedz(zadanie(&f)).await, Ok("tak".into()));
    }
    assert_eq!(ile(), 1);
    f.plik("wersja.txt", "2.1.300 (Claude Code)");
    fs::write(&program, fs::read_to_string(&program).unwrap() + "rem\r\n").unwrap();
    assert_eq!(k.odpowiedz(zadanie(&f)).await, za_stary);
    assert_eq!(ile(), 2);
}

#[tokio::test]
async fn konto_bez_adresu() {
    let nie_wiem = Err(BladKlod::Inny("Claude Code nie powiedział, na jakim koncie działa.".into()));
    for (konto, wynik) in [
        (KONTO, Ok("tak".to_owned())),
        (r#"{"loggedIn":true,"authMethod":"third_party","apiProvider":"bedrock"}"#, Ok("tak".into())),
        (r#"{"loggedIn":true,"authMethod":"claude.ai","email":"ola@przyklad.pl"}"#, Ok("tak".into())),
        (r#"{"loggedIn":true,"authMethod":"claude.ai"}"#, nie_wiem.clone()),
        (r#"{"loggedIn":true,"authMethod":"claude.ai","email":null,"mail":"ola@przyklad.pl"}"#, nie_wiem.clone()),
        (r#"{"loggedIn":true,"authMethod":"cos_nowego"}"#, nie_wiem.clone()),
        ("{}", nie_wiem.clone()),
        ("[]", nie_wiem),
    ] {
        let f = Folder::nowy();
        let (k, _) = udawany(&f, "2.1.350 (Claude Code)", konto);
        assert_eq!(k.odpowiedz(zadanie(&f)).await, wynik, "{konto}");
    }
}

#[test]
fn sama_nazwa_konta_tez_znika() {
    let l = Path::new(r"C:\ProgramData\Przesmyk-ab12\1");
    let czyste = |u: &str, t: &str| Wlasciciel { poczta: None, uzytkownik: Some(u.into()) }.przepusc(t, l).unwrap();
    assert_eq!(czyste("nowakowska", "Autorem jest Nowakowska."), "Autorem jest WŁAŚCICIEL.");
    assert_eq!(czyste("ola.n88", "Konto ola.n88, folder /home/ola.n88/x"), "Konto WŁAŚCICIEL, folder /home/WŁAŚCICIEL/x");
    // Krótka albo ogólna nazwa psułaby zwykłe zdania, a dłuższe słowo to nie to samo
    for (u, t) in [
        ("praca", "Ta praca jest gotowa."),
        ("administrator", "Administrator zatwierdza konto."),
        ("Programista", "Programista uruchamia testy."),
        ("user01", "Przykładowe konto to user01."),
        ("nowakowska", "Klasa Nowakowskatest zostaje."),
    ] {
        assert_eq!(czyste(u, t), t);
    }
    assert_eq!(czyste("praca", r"C:\Users\praca\x"), r"C:\Users\WŁAŚCICIEL\x");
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
