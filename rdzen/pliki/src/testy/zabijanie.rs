//! Odbiorca w osobnym procesie, zabijany w przypadkowych chwilach. Strumienie idą zwykłym TCP na 127.0.0.1.

use super::*;
use async_trait::async_trait;
use std::process::{Child, Command, Stdio};
use tokio::net::{TcpListener, TcpStream};
use wspolne::styki::{BladSieci, Kanal, Strumien};

const KAWALEK: u32 = 64 << 10;

fn strumien(t: TcpStream) -> Strumien {
    let _ = t.set_nodelay(true);
    let (r, w) = t.into_split();
    Strumien { pisz: Box::new(w), czytaj: Box::new(r) }
}

struct Tcp(u16);
#[async_trait]
impl Kanal for Tcp {
    async fn otworz(&self) -> Result<Strumien, BladSieci> {
        TcpStream::connect(("127.0.0.1", self.0)).await.map(strumien).map_err(|_| BladSieci::PozaZasiegiem)
    }
}

/// Uruchamiane tylko przez [`zabity_proces_wznawia`] w osobnym procesie.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "to jest drugi proces próby zabity_proces_wznawia"]
async fn proces_odbiorcy() {
    let Ok(gdzie) = std::env::var("PRZESMYK_PROBA_ODBIORCA") else { return };
    let gdzie = PathBuf::from(gdzie);
    let co: Paczka = serde_json::from_slice(&fs::read(gdzie.join("paczka.json")).unwrap()).unwrap();
    let f = Folder(gdzie.clone());
    let mut b = Strona::nowa(&f, "stan-b", KAWALEK);
    std::mem::forget(f); // folder sprząta proces, który nas uruchomił
    b.p.posprzataj(vec![co.nr]).await;
    b.p.przyjmij(b.ja, co, gdzie.join("pobrane")).await.unwrap();
    let nasluch = TcpListener::bind("127.0.0.1:0").await.unwrap();
    fs::write(gdzie.join("port.nowy"), nasluch.local_addr().unwrap().port().to_string()).unwrap();
    fs::rename(gdzie.join("port.nowy"), gdzie.join("port")).unwrap();
    let (p, ja) = (b.dyn_(), b.ja);
    tokio::spawn(async move {
        loop {
            let (t, _) = nasluch.accept().await.unwrap();
            let p = p.clone();
            tokio::spawn(async move { p.strumien(ja, strumien(t)).await });
        }
    });
    let gotowe = b.odebrana().await;
    fs::write(gdzie.join("gotowe"), format!("{gotowe:?}")).unwrap();
    std::future::pending::<()>().await;
}

struct Zabijany(Child);
impl Drop for Zabijany {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

async fn uruchom(f: &Folder) -> (Zabijany, Arc<Tcp>) {
    let _ = fs::remove_file(f.0.join("port"));
    let c = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "testy::zabijanie::proces_odbiorcy", "--ignored", "--nocapture"])
        .env("PRZESMYK_PROBA_ODBIORCA", &f.0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let c = Zabijany(c);
    for _ in 0..2000 {
        if let Ok(p) = fs::read_to_string(f.0.join("port")) {
            return (c, Arc::new(Tcp(p.parse().unwrap())));
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("drugi proces nie wstał");
}

#[tokio::test(flavor = "multi_thread")]
async fn zabity_proces_wznawia() {
    let f = Folder::nowy("zabity");
    let folder = przyklad(&f, "zdjęcia");
    let film = f.plik("film.mkv", losowe(60_000_000));
    let a = Strona::nowa(&f, "stan-a", KAWALEK);
    let nr = Nr::losowy();
    let s = a.p.spisz(nr, vec![film.clone(), folder.clone()]).await.unwrap();
    fs::write(f.0.join("paczka.json"), serde_json::to_vec(&zapowiedz(nr, &s)).unwrap()).unwrap();
    let (mut zabitych, mut gotowa) = (0, false);
    while !gotowa {
        let (proces, kanal) = uruchom(&f).await;
        let ap = a.p.clone();
        let mut wysylka = tokio::spawn(async move { ap.wyslij(nr, kanal).await });
        // Pierwsze dwanaście razy ginie szybko, potem dostaje coraz więcej czasu.
        let ms = rand::rng().random_range(5..120) + if zabitych > 12 { (zabitych - 12) * 200 } else { 0 };
        match tokio::time::timeout(Duration::from_millis(ms), &mut wysylka).await {
            Ok(w) => gotowa = w.unwrap().is_ok(),
            Err(_) => {
                drop(proces);
                zabitych += 1;
                let w = tokio::time::timeout(Duration::from_secs(30), wysylka).await.expect("nadawca zawisł").unwrap();
                assert!(matches!(w, Ok(()) | Err(BladPlikow::Droga(_))), "{w:?}");
            }
        }
        assert!(zabitych < 60, "nie idzie do przodu");
    }
    println!("zabity {zabitych} razy");
    assert!(zabitych >= 5);
    let cel = f.0.join("pobrane");
    assert_eq!(resztki(&cel), [""; 0]);
    assert_eq!(fs::read_dir(&cel).unwrap().count(), 2, "ani jednego dodatkowego egzemplarza");
    assert!(fs::read(cel.join("film.mkv")).unwrap() == fs::read(film).unwrap());
    assert_eq!(drzewo(&cel.join("zdjęcia")), drzewo(&folder));
}
