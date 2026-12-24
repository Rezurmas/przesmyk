//! Próby całej przesyłki, od spisania do gotowych plików. Każda w swoim folderze w TEMP.

mod awarie;
mod lacze;
mod nazwy;
mod podstawy;
mod zabijanie;
mod zla_strona;

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

use rand::{Rng, RngCore};
use tokio::sync::mpsc;
use wspolne::{
    Klucz, Nr,
    protokol::Paczka,
    styki::{BladPlikow, Pliki, Spisane, ZdarzeniePlikow},
};

use crate::{Miejsce, Przesylki, Ustawienia, uruchom_z};
use lacze::Lacze;

/// Mały kawałek sprawia, że granice plików i kawałków mijają się na wszystkie sposoby.
fn ustawienia(kawalek: u32) -> Ustawienia {
    Ustawienia {
        kawalek,
        cisza: Duration::from_secs(20),
        bicie: Duration::from_millis(200),
        postep: Duration::from_millis(20),
        przeszkody: Duration::from_secs(5),
        ..Ustawienia::default()
    }
}

pub struct Folder(pub PathBuf);
impl Folder {
    pub fn nowy(n: &str) -> Self {
        let f = std::env::temp_dir().join("przesmyk-proby-plikow").join(format!("{n}-{}", Nr::losowy().krotko()));
        fs::create_dir_all(&f).unwrap();
        Self(f)
    }
    pub fn plik(&self, n: &str, tresc: impl AsRef<[u8]>) -> PathBuf {
        let p = self.0.join(n);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, tresc).unwrap();
        p
    }
}
impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(crate::windows::doslowna(&self.0).unwrap());
    }
}

/// Jeden komputer w próbie.
pub struct Strona {
    pub p: Arc<Przesylki>,
    pub z: mpsc::UnboundedReceiver<ZdarzeniePlikow>,
    pub wolne: Arc<AtomicU64>,
    pub ja: Klucz,
}

impl Strona {
    pub fn nowa(f: &Folder, nazwa: &str, kawalek: u32) -> Self {
        Self::z(f, nazwa, ustawienia(kawalek))
    }
    pub fn z(f: &Folder, nazwa: &str, u: Ustawienia) -> Self {
        let wolne = Arc::new(AtomicU64::new(u64::MAX));
        let w = wolne.clone();
        let m = Miejsce::nowe(crate::miejsce::ZOSTAW, Arc::new(move |_| Ok(w.load(Relaxed))));
        let (p, z) = uruchom_z(f.0.join(nazwa), m, u).unwrap();
        Self { p: Arc::new(p), z, wolne, ja: Klucz([7; 32]) }
    }
    pub fn dyn_(&self) -> Arc<dyn Pliki> {
        self.p.clone()
    }
    /// Wszystkie zdarzenia, które są już w kolejce.
    pub fn zdarzenia(&mut self) -> Vec<ZdarzeniePlikow> {
        std::iter::from_fn(|| self.z.try_recv().ok()).collect()
    }
    pub async fn czekaj_na(&mut self, co: &str, f: impl Fn(&ZdarzeniePlikow) -> bool) -> ZdarzeniePlikow {
        let szukaj = async {
            loop {
                let z = self.z.recv().await.expect("koniec zdarzeń");
                if f(&z) {
                    return z;
                }
            }
        };
        tokio::time::timeout(Duration::from_secs(20), szukaj).await.unwrap_or_else(|_| panic!("nie doczekałem się: {co}"))
    }
    pub async fn odebrana(&mut self) -> Vec<PathBuf> {
        match self.czekaj_na("odebrana", |z| matches!(z, ZdarzeniePlikow::Odebrana { .. })).await {
            ZdarzeniePlikow::Odebrana { gdzie, .. } => gdzie,
            _ => unreachable!(),
        }
    }
}

pub fn zapowiedz(nr: Nr, s: &Spisane) -> Paczka {
    Paczka { nr, nazwa: s.nazwa.clone(), plikow: s.plikow, bajty: s.bajty, do_pytania: None }
}

/// Nadawca, odbiorca i zgoda na paczkę z podanych źródeł.
pub struct Para {
    pub a: Strona,
    pub b: Strona,
    pub nr: Nr,
    pub spisane: Spisane,
    pub cel: PathBuf,
}

impl Para {
    pub async fn nowa(f: &Folder, kawalek: u32, zrodla: Vec<PathBuf>) -> Self {
        Self::z(f, ustawienia(kawalek), ustawienia(kawalek), zrodla).await
    }
    pub async fn z(f: &Folder, ua: Ustawienia, ub: Ustawienia, zrodla: Vec<PathBuf>) -> Self {
        let (a, b) = (Strona::z(f, "stan-a", ua), Strona::z(f, "stan-b", ub));
        let (nr, cel) = (Nr::losowy(), f.0.join("pobrane").join("Ola"));
        let spisane = a.p.spisz(nr, zrodla).await.unwrap();
        b.p.przyjmij(a.ja, zapowiedz(nr, &spisane), cel.clone()).await.unwrap();
        Self { a, b, nr, spisane, cel }
    }
    pub fn lacze(&self) -> Arc<Lacze> {
        Lacze::nowe(self.b.dyn_(), self.a.ja)
    }
    pub async fn wyslij(&self, l: &Arc<Lacze>) -> Result<(), BladPlikow> {
        let r = tokio::time::timeout(Duration::from_secs(120), self.a.p.wyslij(self.nr, l.clone())).await.expect("wysyłka zawisła");
        l.ucichnij().await;
        r
    }
    /// Odbiorca pada i wstaje na tych samych plikach.
    pub async fn odbiorca_wstaje(&mut self, f: &Folder, u: Ustawienia) -> Result<(), BladPlikow> {
        self.b = Strona::z(f, "stan-b", u);
        self.b.p.posprzataj(vec![self.nr]).await;
        self.b.p.przyjmij(self.a.ja, zapowiedz(self.nr, &self.spisane), self.cel.clone()).await
    }
}

pub fn losowe(n: usize) -> Vec<u8> {
    let mut b = vec![0; n];
    rand::rng().fill_bytes(&mut b);
    b
}

/// Folder z plikami różnej wielkości, pustymi i zagnieżdżonymi.
pub fn przyklad(f: &Folder, n: &str) -> PathBuf {
    let mut r = rand::rng();
    for i in 0..12 {
        let ile = [0, 1, 7, 1000, 4096, 5000][r.random_range(0..6)];
        f.plik(&format!("{n}/{}/plik {i}.bin", ["a", "b/c", "."][i % 3]), losowe(ile));
    }
    f.plik(&format!("{n}/zeros.txt"), vec![b'x'; 9000]);
    f.plik(&format!("{n}/zażółć gęślą jaźń.txt"), "ąęć");
    for p in ["pusty", "głęboko/też pusty"] {
        fs::create_dir_all(f.0.join(n).join(p)).unwrap();
    }
    f.0.join(n)
}

/// Wszystko pod folderem: ścieżka względna i treść, a dla folderów brak treści.
pub fn drzewo(p: &Path) -> Vec<(String, Option<Vec<u8>>)> {
    fn zbierz(k: &Path, p: &Path, w: &mut Vec<(String, Option<Vec<u8>>)>) {
        for e in fs::read_dir(p).unwrap().flatten() {
            let (q, folder) = (e.path(), e.file_type().unwrap().is_dir());
            let n = q.strip_prefix(k).unwrap().to_string_lossy().into_owned();
            w.push((n, (!folder).then(|| fs::read(&q).unwrap())));
            if folder {
                zbierz(k, &q, w);
            }
        }
    }
    let mut w = vec![];
    if p.is_dir() {
        zbierz(p, p, &mut w);
    } else {
        w.push((String::new(), Some(fs::read(p).unwrap())));
    }
    w.sort();
    w
}

/// Czego w folderze na pliki nie powinno być po skończonej paczce.
pub fn resztki(cel: &Path) -> Vec<String> {
    let mut w: Vec<_> = fs::read_dir(cel).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    w.retain(|n| n.starts_with(".przesmyk"));
    w
}
