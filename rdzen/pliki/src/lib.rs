//! Przesyłanie plików i folderów z wznawianiem.
//!
//! Kto, komu i za czyją zgodą, wie silnik. Tu są tylko dane: spis paczki, kawałki, sumy i miejsce na dysku.
//! W folderze roboczym każda paczka ma swój podfolder, `do-<numer>` u nadawcy i `od-<numer>` u odbiorcy. Są osobne,
//! bo druga strona zna numery naszych paczek i mogłaby zapowiedzieć własną pod takim samym.

mod bledy;
mod koniec;
mod mapa;
mod miejsce;
mod nazwy;
mod odbior;
mod postep;
mod protokol;
mod spis;
mod windows;
mod wysylka;
mod zrodlo;

#[cfg(test)]
mod testy;

use std::{
    collections::HashMap,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard},
    time::Duration,
};

use async_trait::async_trait;
use tokio::{sync::mpsc, task::spawn_blocking, time::timeout};
use wspolne::{
    Klucz, Nr,
    protokol::Paczka,
    styki::{BladPlikow, Kanal, Pliki, Spisane, Strumien, ZdarzeniePlikow},
};

pub use miejsce::Miejsce;
use odbior::{Odbior, ZapisStanu, folder_danych, usun_dane};
use protokol::{Naglowek, OdOdbiorcy, Rodzaj};
use zrodlo::Zrodlo;

pub(crate) fn zamek<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// W próbach wszystko jest mniejsze i szybsze.
pub(crate) struct Ustawienia {
    pub kawalek: u32,
    pub strumieni: usize,
    /// Po takiej ciszy druga strona zawisła, choć połączenie wygląda na żywe.
    pub cisza: Duration,
    /// Nagłówek nowego strumienia przychodzi od razu albo wcale.
    pub naglowek: Duration,
    pub bicie: Duration,
    pub postep: Duration,
    /// Jak długo czekać na plik, który chwilowo trzyma inny program.
    pub przeszkody: Duration,
    /// Po tylu zapisach dysk udaje pełny.
    #[cfg(test)]
    pub zapisow_do_konca: Option<std::sync::atomic::AtomicI64>,
}

#[cfg(test)]
impl Ustawienia {
    fn udaj_pelny_dysk(&self) -> std::io::Result<()> {
        use std::sync::atomic::Ordering::Relaxed;
        match &self.zapisow_do_konca {
            Some(z) if z.fetch_sub(1, Relaxed) <= 0 => Err(std::io::Error::from_raw_os_error(112)),
            _ => Ok(()),
        }
    }
}

impl Default for Ustawienia {
    fn default() -> Self {
        Self {
            kawalek: 4 << 20,
            strumieni: 4,
            cisza: Duration::from_secs(120),
            naglowek: Duration::from_secs(10),
            bicie: Duration::from_secs(2),
            postep: Duration::from_millis(300),
            przeszkody: Duration::from_secs(20),
            #[cfg(test)]
            zapisow_do_konca: None,
        }
    }
}

pub(crate) struct Wnetrze {
    roboczy: PathBuf,
    miejsce: Miejsce,
    zdarzenia: mpsc::UnboundedSender<ZdarzeniePlikow>,
    odbierane: Mutex<HashMap<Nr, Arc<Odbior>>>,
    /// Zgoda i porzucenie tej samej paczki nie mogą się przeplatać.
    kolejnosc: Mutex<HashMap<Nr, Arc<tokio::sync::Mutex<()>>>>,
    ust: Ustawienia,
}

fn przerwane<E>(_: E) -> BladPlikow {
    BladPlikow::Dysk("program przerwał zapis".into())
}

impl Wnetrze {
    fn folder_odbioru(&self, nr: &Nr) -> PathBuf {
        self.roboczy.join(format!("od-{nr}"))
    }
    fn folder_wysylki(&self, nr: &Nr) -> PathBuf {
        self.roboczy.join(format!("do-{nr}"))
    }
    fn powiedz(&self, z: ZdarzeniePlikow) {
        let _ = self.zdarzenia.send(z);
    }
    fn blokada(&self, nr: &Nr) -> Arc<tokio::sync::Mutex<()>> {
        zamek(&self.kolejnosc).entry(*nr).or_default().clone()
    }

    async fn zrodlo(&self, nr: Nr) -> Result<Arc<Zrodlo>, BladPlikow> {
        let (p, k) = (self.folder_wysylki(&nr).join("zrodlo.json"), self.ust.kawalek);
        let z = spawn_blocking(move || Zrodlo::wczytaj(&p, k)).await.map_err(przerwane)?;
        z.map(Arc::new).map_err(|_| BladPlikow::Dysk("nie ma już spisu tej paczki".into()))
    }

    /// Paczka może czekać na zgodę całymi dniami, a silnik po restarcie nie każe spisywać od nowa. Spis leży więc na
    /// dysku, a w pamięci jest tylko w czasie wysyłania.
    async fn zapamietaj_zrodlo(&self, nr: Nr, z: Arc<Zrodlo>) -> Result<(), BladPlikow> {
        let f = self.folder_wysylki(&nr);
        let zapis = spawn_blocking(move || {
            fs::create_dir_all(&f)?;
            z.zapisz(&f.join("zrodlo.json"))
        });
        zapis.await.map_err(przerwane)?.map_err(|e| bledy::dysk(&e))
    }
}

pub struct Przesylki {
    w: Arc<Wnetrze>,
}

/// `roboczy` to folder na stan przesyłek. Same dane leżą obok miejsca docelowego.
pub fn uruchom(roboczy: PathBuf, m: Miejsce) -> anyhow::Result<(Arc<dyn Pliki>, mpsc::UnboundedReceiver<ZdarzeniePlikow>)> {
    let (p, z) = uruchom_z(roboczy, m, Ustawienia::default())?;
    Ok((Arc::new(p), z))
}

pub(crate) fn uruchom_z(
    roboczy: PathBuf,
    miejsce: Miejsce,
    ust: Ustawienia,
) -> anyhow::Result<(Przesylki, mpsc::UnboundedReceiver<ZdarzeniePlikow>)> {
    fs::create_dir_all(&roboczy)?;
    let (zdarzenia, odbiornik) = mpsc::unbounded_channel();
    let w = Wnetrze {
        roboczy: windows::doslowna(&roboczy)?,
        miejsce,
        zdarzenia,
        odbierane: Mutex::default(),
        kolejnosc: Mutex::default(),
        ust,
    };
    Ok((Przesylki { w: Arc::new(w) }, odbiornik))
}

#[async_trait]
impl Pliki for Przesylki {
    async fn spisz(&self, nr: Nr, zrodla: Vec<PathBuf>) -> Result<Spisane, BladPlikow> {
        let k = self.w.ust.kawalek;
        let z = Arc::new(spawn_blocking(move || Zrodlo::zbierz(zrodla, None, k)).await.map_err(przerwane)??);
        let spisane = z.spisane.clone();
        tracing::info!(nr = %nr.krotko(), plikow = spisane.plikow, bajty = spisane.bajty, "paczka spisana");
        self.w.zapamietaj_zrodlo(nr, z).await?;
        Ok(spisane)
    }

    async fn wyslij(&self, nr: Nr, kanal: Arc<dyn Kanal>) -> Result<(), BladPlikow> {
        wysylka::wyslij(&self.w, nr, kanal).await
    }

    async fn przyjmij(&self, od: Klucz, co: Paczka, cel: PathBuf) -> Result<(), BladPlikow> {
        let nr = co.nr;
        let blokada = self.w.blokada(&nr);
        let _sam = blokada.lock().await;
        if let Some(o) = zamek(&self.w.odbierane).get(&nr) {
            return if o.od == od { Ok(()) } else { Err(BladPlikow::ZlySpis) };
        }
        let w = self.w.clone();
        let (o, gdzie) = spawn_blocking(move || Odbior::przyjmij(w, od, co, &cel)).await.map_err(przerwane)??;
        zamek(&self.w.odbierane).insert(nr, Arc::new(o));
        if let Some(gdzie) = gdzie {
            self.w.powiedz(ZdarzeniePlikow::Odebrana { nr, gdzie });
        }
        Ok(())
    }

    async fn strumien(&self, od: Klucz, mut s: Strumien) {
        let Ok(Ok(n)) = timeout(self.w.ust.naglowek, Naglowek::czytaj(&mut s.czytaj)).await else { return };
        let o = zamek(&self.w.odbierane).get(&n.nr).filter(|o| o.od == od).cloned();
        match (n.rodzaj, o) {
            (Rodzaj::Sterujacy, Some(o)) => o.sterujacy(n, s).await,
            (Rodzaj::Dane, Some(o)) => o.dane(n, s).await,
            (Rodzaj::Sterujacy, None) => {
                use tokio::io::AsyncWriteExt;
                if s.pisz.write_all(&OdOdbiorcy::Nieznana.bajty()).await.is_ok() {
                    let _ = s.pisz.shutdown().await;
                }
            }
            (Rodzaj::Dane, None) => {}
        }
    }

    async fn porzuc(&self, nr: Nr) {
        let blokada = self.w.blokada(&nr);
        let _sam = blokada.lock().await;
        let odbior = zamek(&self.w.odbierane).remove(&nr);
        if let Some(o) = odbior {
            o.porzuc().await;
        }
        let foldery = [self.w.folder_wysylki(&nr), self.w.folder_odbioru(&nr)];
        let _ = spawn_blocking(move || foldery.iter().for_each(|f| usun_stan(f, &nr))).await;
        zamek(&self.w.kolejnosc).remove(&nr);
    }

    async fn posprzataj(&self, zostaw: Vec<Nr>) {
        let roboczy = self.w.roboczy.clone();
        let _ = spawn_blocking(move || {
            let Ok(wpisy) = fs::read_dir(&roboczy) else { return };
            for w in wpisy.flatten() {
                let n = w.file_name();
                let nr = n.to_str().and_then(|n| n.strip_prefix("do-").or_else(|| n.strip_prefix("od-")));
                if let Some(nr) = nr.and_then(|n| n.parse::<Nr>().ok()).filter(|n| !zostaw.contains(n)) {
                    usun_stan(&w.path(), &nr);
                }
            }
        })
        .await;
    }
}

/// Kasuje folder stanu, a przedtem niedokończone dane, na które wskazuje.
fn usun_stan(f: &Path, nr: &Nr) {
    let stan = fs::read(f.join("stan.json")).ok().and_then(|b| serde_json::from_slice::<ZapisStanu>(&b).ok());
    // Bez folderu docelowego nie wiadomo, czy dane zniknęły, czy tylko dysk jest teraz odłączony
    let bez_danych = |cel: &Path| fs::metadata(cel).and_then(|_| usun_dane(&folder_danych(cel, nr), nr));
    if let Some(s) = stan
        && let Err(e) = bez_danych(Path::new(&s.cel))
    {
        // Stan zostaje, więc następny start spróbuje jeszcze raz
        tracing::warn!(nr = %nr.krotko(), kod = e.raw_os_error(), "resztki paczki zostają do następnego startu");
        return;
    }
    match fs::remove_dir_all(f) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            tracing::warn!(nr = %nr.krotko(), kod = e.raw_os_error(), "nie mogę skasować stanu paczki");
        }
        _ => {}
    }
}
