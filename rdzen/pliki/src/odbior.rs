//! Strona odbiorcy: jedna paczka, na którą jest zgoda.
//!
//! Stan w `<roboczy>/od-<numer>`: `stan.json` mówi, dokąd idą dane, `spis` i `mapa` co jest w paczce i co już doszło,
//! a `koniec` które pliki dostały właściwe nazwy. Same dane leżą w ukrytym folderze obok miejsca docelowego, więc
//! na końcu wystarczy zmiana nazwy. Zapisujący kawałki trzymają `zapisy` do odczytu, a kto chce dane skasować albo
//! sprawdzić, bierze `zapisy` do zapisu i czeka, aż nikt już nie pisze.

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    os::windows::fs::FileExt,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering::Relaxed},
    },
    time::Instant,
};

use serde::{Deserialize, Serialize};
use tokio::{
    io::AsyncWriteExt,
    select,
    sync::{RwLock, mpsc, watch},
    task::{JoinSet, spawn_blocking},
    time::{interval, sleep_until},
};
use tokio_util::sync::CancellationToken;
use wspolne::{
    Klucz, Nr,
    okno::{NAZWA_NA_KARCIE, nazwa_0_1_1, nazwa_pliku},
    protokol::Paczka,
    styki::{BladPlikow, Strumien, ZdarzeniePlikow},
};

use crate::{
    Wnetrze,
    bledy::{dysk, ponawiaj},
    koniec,
    mapa::{Mapa, Suma, zapisz_trwale},
    miejsce::{Rezerwacja, na_dysku},
    nazwy,
    postep::Miernik,
    protokol::{Kawalek, MAX_BRAKOW, Naglowek, OdNadawcy, OdOdbiorcy, ZAPISANY, ZLA_SUMA, dokladnie},
    spis::{Czesc, Spis, Uklad, rozpakuj},
    windows::{Czuwanie, doslowna, ukryj},
    zamek,
};

/// Karta nie mówi, ile jest folderów. Tyle może ich być ponad liczbę plików, w uczciwych paczkach prawie zawsze jest ich mniej niż plików.
const WOLNYCH_FOLDEROW: u64 = 50_000;

/// Tyle razy całość może się nie zgodzić z sumami po ponownym przysłaniu, zanim uznamy dysk za zepsuty.
const RUND: u32 = 3;

#[derive(Serialize, Deserialize)]
pub struct ZapisStanu {
    pub od: Klucz,
    pub cel: String,
}

pub struct Odbior {
    pub nr: Nr,
    pub od: Klucz,
    paczka: Paczka,
    w: Arc<Wnetrze>,
    pub(crate) cel: PathBuf,
    pub(crate) stan_folder: PathBuf,
    pub(crate) tmp: PathBuf,
    rezerwacja: Mutex<Option<Rezerwacja>>,
    stan: tokio::sync::Mutex<Stan>,
    proba: Mutex<Option<(u64, CancellationToken)>>,
    pub(crate) porzucony: CancellationToken,
    /// Coś poszło źle po naszej stronie i silnik już o tym wie. Do jego decyzji nic nie przyjmujemy.
    przerwany: AtomicBool,
    rundy: AtomicU32,
}

#[derive(Default)]
struct Stan {
    wersja: Option<Arc<Wersja>>,
    skonczona: bool,
    koniec: Option<watch::Receiver<Option<Wynik>>>,
}

#[derive(Clone)]
enum Wynik {
    Cala,
    Braki(Vec<u32>),
    Blad,
}

pub struct Wersja {
    pub id: Suma,
    pub spis: Spis,
    /// Względem [`Self::katalog`], po jednej na wpis.
    pub sciezki: Vec<PathBuf>,
    pub uklad: Uklad,
    pub katalog: PathBuf,
    pub mapa: Mutex<Mapa>,
    utworzone: Vec<AtomicBool>,
    licznik: Mutex<Licznik>,
    zapisy: Arc<RwLock<()>>,
}

/// Bajty po rozpakowaniu. Pod jednym zamkiem, żeby kawałek, który właśnie trafia na dysk, ani nie zniknął z postępu, ani nie liczył się dwa razy.
#[derive(Default)]
struct Licznik {
    zapisane: u64,
    w_drodze: u64,
}

/// Udział w postępie kawałka, który dopiero leci. Znika razem z nim, gdy strumień się zerwie albo suma się nie zgodzi.
struct WDrodze {
    wersja: Arc<Wersja>,
    ile: u64,
}

impl WDrodze {
    fn doszlo(&mut self, ile: u64) {
        let mut l = zamek(&self.wersja.licznik);
        l.w_drodze = l.w_drodze.saturating_sub(self.ile).saturating_add(ile);
        self.ile = ile;
    }

    fn zapisany(mut self, bajty: u64) {
        let mut l = zamek(&self.wersja.licznik);
        l.w_drodze = l.w_drodze.saturating_sub(std::mem::take(&mut self.ile));
        l.zapisane = l.zapisane.saturating_add(bajty);
    }
}

impl Drop for WDrodze {
    fn drop(&mut self) {
        self.doszlo(0);
    }
}

pub fn folder_danych(cel: &Path, nr: &Nr) -> PathBuf {
    cel.join(format!(".przesmyk-{nr}"))
}

/// Kasuje tylko nasz folder danych i tylko wtedy, gdy to prawdziwy folder, a nie dowiązanie dokądś.
pub fn usun_dane(tmp: &Path, nr: &Nr) -> io::Result<()> {
    if tmp.file_name().is_none_or(|n| n.to_string_lossy() != format!(".przesmyk-{nr}")) {
        return Ok(());
    }
    match fs::symlink_metadata(tmp) {
        Ok(m) if m.is_dir() && !m.is_symlink() => {
            ponawiaj(std::time::Duration::from_secs(5), || match fs::remove_dir_all(tmp) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
                w => w,
            })
        }
        _ => Ok(()),
    }
}

/// Miejsce potrzebne, zanim przyjdzie spis z dokładnymi rozmiarami.
fn szacunek(p: &Paczka) -> u64 {
    p.bajty.saturating_add(p.plikow.saturating_mul(5120)).saturating_add(1 << 20)
}

/// Człowiek zgodził się na to, co było na karcie: nazwę, liczbę plików i rozmiar. Nic innego nie może trafić na dysk.
fn zgodny(spis: &Spis, zgoda: &Paczka) -> bool {
    let wierzch: Vec<_> = spis.wierzch().collect();
    let Some(pierwsza) = wierzch.first() else { return false };
    let nazwa = nazwy::paczki(&spis.wpisy[*pierwsza].nazwa, wierzch.len());
    let foldery = spis.wpisy.len() as u64 - spis.plikow();
    // Dłuższa nazwa jest tylko w zgodzie zapisanej przez wersję 0.1.1. Krótszej po staremu nie wolno sprawdzać, bo tamta gubi końcówkę.
    let przytnij = if zgoda.nazwa.chars().count() > NAZWA_NA_KARCIE { nazwa_0_1_1 } else { nazwa_pliku };
    // Nazwa w zapowiedzi przeszła już przez to raz, a drugi raz potrafi się jeszcze skrócić, stąd dwa razy
    przytnij(&przytnij(&nazwa)) == przytnij(&zgoda.nazwa)
        && spis.bajty().is_some_and(|b| b <= zgoda.bajty)
        && spis.plikow() <= zgoda.plikow
        && foldery <= zgoda.plikow.saturating_add(WOLNYCH_FOLDEROW)
}

impl Odbior {
    /// Zgoda jest. Odczytuje, co zostało po poprzednim uruchomieniu, i rezerwuje miejsce na resztę.
    /// Drugi element to gotowe pliki, gdy paczka była już skończona, a silnik o tym nie wiedział.
    pub fn przyjmij(w: Arc<Wnetrze>, od: Klucz, paczka: Paczka, cel: &Path) -> Result<(Self, Option<Vec<PathBuf>>), BladPlikow> {
        let nr = paczka.nr;
        let blad = |e: io::Error| dysk(&e);
        let cel = doslowna(cel).map_err(blad)?;
        fs::create_dir_all(&cel).map_err(blad)?;
        let stan_folder = w.folder_odbioru(&nr);
        fs::create_dir_all(&stan_folder).map_err(blad)?;
        let stan_plik = stan_folder.join("stan.json");
        let stary = fs::read(&stan_plik).ok().and_then(|b| serde_json::from_slice::<ZapisStanu>(&b).ok());
        match stary {
            Some(z) if z.od != od => return Err(BladPlikow::ZlySpis),
            Some(z) if Path::new(&z.cel) == cel => {}
            inny => {
                // Folder na pliki przeniesiono gdzie indziej albo zapis się nie udał: zaczynamy od nowa w nowym miejscu
                if let Some(z) = inny {
                    let _ = usun_dane(&folder_danych(Path::new(&z.cel), &nr), &nr);
                }
                for n in ["spis", "mapa", "koniec"] {
                    let _ = fs::remove_file(stan_folder.join(n));
                }
                let cel = cel.to_str().ok_or(BladPlikow::Dysk("nazwa folderu na pliki jest nieczytelna".into()))?;
                let z = serde_json::to_vec(&ZapisStanu { od, cel: cel.into() }).map_err(|e| dysk(&e.into()))?;
                zapisz_trwale(&stan_plik, &z).map_err(blad)?;
            }
        }
        let tmp = folder_danych(&cel, &nr);
        let o = Self {
            nr,
            od,
            w,
            cel,
            stan_folder,
            tmp,
            rezerwacja: Mutex::default(),
            stan: Default::default(),
            proba: Mutex::default(),
            porzucony: CancellationToken::new(),
            przerwany: AtomicBool::new(false),
            rundy: AtomicU32::new(0),
            paczka,
        };
        let mut wersja = o.wczytaj().map_err(blad)?;
        if let Some(v) = &wersja {
            if let Some(gdzie) = koniec::wznow(&o, v).map_err(blad)? {
                return Ok((Self { stan: tokio::sync::Mutex::new(Stan { skonczona: true, ..Stan::default() }), ..o }, Some(gdzie)));
            }
            if !v.katalog.is_dir() {
                wersja = None;
            }
        }
        if wersja.is_none() {
            let _ = usun_dane(&o.tmp, &nr); // i tak zniknęłyby przy nowym spisie, a do tego czasu zabierałyby miejsce
        }
        let ile = wersja.as_ref().map_or_else(|| szacunek(&o.paczka), |v| v.brakuje_na_dysku());
        let r = o.w.miejsce.zarezerwuj(&o.cel, ile, None)?;
        *zamek(&o.rezerwacja) = Some(r);
        Ok((Self { stan: tokio::sync::Mutex::new(Stan { wersja: wersja.map(Arc::new), ..Stan::default() }), ..o }, None))
    }

    /// Wersja z poprzedniego uruchomienia, jeżeli jej spis i dane są na miejscu.
    fn wczytaj(&self) -> io::Result<Option<Wersja>> {
        let b = match fs::read(self.stan_folder.join("spis")) {
            Ok(b) => b,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(e),
        };
        let Some((id, json)) = b.split_first_chunk::<32>() else { return Ok(None) };
        let Some(v) = self.zbuduj(json, id) else { return Ok(None) };
        if self.stan_folder.join("koniec").exists() {
            // Zostało najwyżej kilka zmian nazw, a folder z danymi mógł już zniknąć
            return Ok(Some(v));
        }
        if !v.katalog.is_dir() {
            // Ktoś skasował ukryty folder z danymi albo leży tam folder z wersji 0.1.1, patrz `zbuduj`
            let _ = fs::remove_file(self.stan_folder.join("mapa"));
            return Ok(None);
        }
        let mapa = Mapa::otworz(&self.stan_folder.join("mapa"), id, v.uklad.kawalkow())?;
        let zapisane = v.uklad.bajty_z(|i| mapa.suma(i).is_some());
        let v = Wersja { mapa: Mutex::new(mapa), licznik: Mutex::new(Licznik { zapisane, w_drodze: 0 }), ..v };
        for (i, w) in v.spis.wpisy.iter().enumerate() {
            let jest = w.bajty.is_some_and(|b| fs::metadata(v.katalog.join(&v.sciezki[i])).is_ok_and(|m| m.len() == b));
            v.utworzone[i].store(jest, Relaxed);
        }
        Ok(Some(v))
    }

    /// Sprawdza cudzy spis. `None`: odrzucony.
    fn zbuduj(&self, json: &[u8], id: &Suma) -> Option<Wersja> {
        let spis = Spis::wczytaj(json, id)?;
        if !zgodny(&spis, &self.paczka) {
            tracing::warn!(nr = %self.nr.krotko(), "w paczce jest co innego, niż było na karcie");
            return None;
        }
        let sciezki = spis.sciezki()?;
        let uklad = Uklad::nowy(&spis.wpisy, self.w.ust.kawalek)?;
        let krotko: String = id[..8].iter().map(|b| format!("{b:02x}")).collect();
        // Folder, w którym wersja 0.1.1 ma „strona.url”, zostaje pod inną nazwą, więc taka paczka idzie raz od nowa
        let krotko = if spis.inaczej_niz_0_1_1() { krotko + "_" } else { krotko };
        Some(Wersja {
            id: *id,
            utworzone: spis.wpisy.iter().map(|_| AtomicBool::new(false)).collect(),
            licznik: Mutex::default(),
            katalog: self.tmp.join(krotko),
            mapa: Mutex::new(Mapa::pusta()),
            zapisy: Arc::default(),
            sciezki,
            uklad,
            spis,
        })
    }

    /// Nowa wersja zastępuje poprzednią razem z jej danymi.
    fn zaloz(&self, json: &[u8], id: &Suma) -> Result<Wersja, BladPlikow> {
        let blad = |e: io::Error| dysk(&e);
        let v = self.zbuduj(json, id).ok_or(BladPlikow::ZlySpis)?;
        for n in ["mapa", "koniec", "spis"] {
            match fs::remove_file(self.stan_folder.join(n)) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(dysk(&e)),
                _ => {}
            }
        }
        usun_dane(&self.tmp, &self.nr).map_err(blad)?;
        let stara = zamek(&self.rezerwacja).take();
        let r = self.w.miejsce.zarezerwuj(&self.cel, v.brakuje_na_dysku(), stara)?;
        *zamek(&self.rezerwacja) = Some(r);
        fs::create_dir(&self.tmp).map_err(blad)?;
        let _ = ukryj(&self.tmp);
        fs::create_dir(&v.katalog).map_err(blad)?;
        for (_, s) in v.spis.wpisy.iter().zip(&v.sciezki).filter(|(w, _)| w.bajty.is_none()) {
            fs::create_dir(v.katalog.join(s)).map_err(dwie_nazwy)?;
        }
        // Windows sam wymyśla krótkie nazwy w rodzaju „RAPORT~1.PDF”. Plik o takiej nazwie musi powstać pierwszy,
        // inaczej trafiłby w krótką nazwę zupełnie innego pliku.
        for (_, s) in v.spis.wpisy.iter().zip(&v.sciezki).filter(|(w, _)| w.bajty.is_some() && krotka(&w.nazwa)) {
            File::create_new(v.katalog.join(s)).map_err(dwie_nazwy)?;
        }
        let mapa = Mapa::otworz(&self.stan_folder.join("mapa"), id, v.uklad.kawalkow()).map_err(blad)?;
        zapisz_trwale(&self.stan_folder.join("spis"), &[&id[..], json].concat()).map_err(blad)?;
        Ok(Wersja { mapa: Mutex::new(mapa), ..v })
    }

    pub(crate) fn zajete(&self, bajty: u64) {
        if let Some(r) = &*zamek(&self.rezerwacja) {
            r.zajete(na_dysku(bajty));
        }
    }

    pub fn przeszkody(&self) -> std::time::Duration {
        self.w.ust.przeszkody
    }

    /// Paczki nie da się dokończyć po naszej stronie. Silnik zapyta człowieka i zawoła [`crate::Przesylki::porzuc`].
    fn przerwij(&self, blad: BladPlikow) {
        if self.porzucony.is_cancelled() || self.przerwany.swap(true, Relaxed) {
            return;
        }
        tracing::warn!(nr = %self.nr.krotko(), powod = rodzaj(&blad), "przerywam odbieranie paczki");
        if let Some((_, t)) = &*zamek(&self.proba) {
            t.cancel();
        }
        self.w.powiedz(ZdarzeniePlikow::Przerwana { nr: self.nr, blad });
    }

    fn nowa_proba(&self, numer: u64) -> CancellationToken {
        let t = self.porzucony.child_token();
        if let Some((_, stara)) = zamek(&self.proba).replace((numer, t.clone())) {
            stara.cancel();
        }
        t
    }

    pub async fn sterujacy(self: &Arc<Self>, n: Naglowek, s: Strumien) {
        let Strumien { mut pisz, mut czytaj } = s;
        if self.porzucony.is_cancelled() || self.przerwany.load(Relaxed) {
            let _ = odpowiedz(&mut pisz, OdOdbiorcy::Nieznana, true).await;
            return;
        }
        let t = self.nowa_proba(n.proba);
        let _koniec_proby = t.clone().drop_guard();
        let mut czytnik = JoinSet::new();
        let (tx, mut wiadomosci) = mpsc::channel(4);
        czytnik.spawn(async move {
            while let Ok(m) = OdNadawcy::czytaj(&mut czytaj).await {
                if tx.send(m).await.is_err() {
                    break;
                }
            }
        });
        select! {
            _ = t.cancelled() => {}
            _ = self.prowadz(n, &t, &mut pisz, &mut wiadomosci) => {}
        }
    }

    /// `None`: próba się skończyła, dobrze albo źle.
    async fn prowadz(
        self: &Arc<Self>,
        n: Naglowek,
        t: &CancellationToken,
        pisz: &mut Pisz,
        wiadomosci: &mut mpsc::Receiver<OdNadawcy>,
    ) -> Option<()> {
        let mut koniec = {
            let s = self.stan.lock().await;
            if s.skonczona {
                drop(s);
                return odpowiedz(pisz, OdOdbiorcy::Cala, true).await;
            }
            s.koniec.clone()
        };
        let znana = self.stan.lock().await.wersja.clone().filter(|v| v.id == n.wersja || koniec.is_some());
        let wersja = match znana {
            Some(v) => v,
            None => {
                odpowiedz(pisz, OdOdbiorcy::DajSpis, false).await?;
                let spis = loop {
                    match tokio::time::timeout(self.w.ust.cisza, wiadomosci.recv()).await {
                        Ok(Some(OdNadawcy::Spis(b))) => break b,
                        Ok(Some(OdNadawcy::Pracuje)) => {}
                        _ => return None,
                    }
                };
                match self.clone().zainstaluj(spis, n.wersja).await {
                    Ok(v) => v,
                    Err(BladPlikow::ZlySpis) => {
                        let _ = odpowiedz(pisz, OdOdbiorcy::ZlySpis, true).await;
                        self.przerwij(BladPlikow::ZlySpis);
                        return None;
                    }
                    Err(e) => {
                        self.przerwij(e);
                        return None;
                    }
                }
            }
        };
        let _czuwanie = Czuwanie::nowe();
        let mapa = |v: &Wersja| OdOdbiorcy::Mapa(zamek(&v.mapa).bity());
        // Domykanie trwa już od poprzedniej próby: wystarczy poczekać na jego wynik
        let mut bez_mapy = koniec.is_some();
        if !bez_mapy {
            odpowiedz(pisz, mapa(&wersja), false).await?;
        }
        let mut miernik = Miernik::nowy(self.nr, wersja.uklad.razem);
        let mut tyk = interval(self.w.ust.postep);
        let (mut slyszany, mut ostatni_znak, mut ostatni) = (Instant::now(), Instant::now(), u64::MAX);
        loop {
            select! {
                m = wiadomosci.recv() => {
                    slyszany = Instant::now();
                    match m? {
                        OdNadawcy::Pracuje => {}
                        OdNadawcy::Koniec if koniec.is_none() => koniec = Some(self.zacznij_koniec(&wersja).await),
                        OdNadawcy::Koniec => {}
                        OdNadawcy::Spis(_) => return None,
                    }
                }
                w = czekaj(koniec.as_mut()), if koniec.is_some() => {
                    koniec = None;
                    ostatni_znak = Instant::now();
                    match w {
                        Wynik::Cala => return odpowiedz(pisz, OdOdbiorcy::Cala, true).await,
                        Wynik::Braki(_) if bez_mapy => {
                            bez_mapy = false;
                            odpowiedz(pisz, mapa(&wersja), false).await?;
                        }
                        Wynik::Braki(b) => odpowiedz(pisz, OdOdbiorcy::Braki(b), false).await?,
                        Wynik::Blad => return None,
                    }
                }
                _ = tyk.tick() => {
                    let z = wersja.zrobione();
                    let teraz = Instant::now();
                    if z != ostatni && koniec.is_none() {
                        self.w.powiedz(miernik.zdarzenie(z, teraz));
                        (ostatni, ostatni_znak) = (z, teraz);
                        odpowiedz(pisz, OdOdbiorcy::Postep(z), false).await?;
                    } else if teraz.duration_since(ostatni_znak) >= self.w.ust.bicie {
                        ostatni_znak = teraz;
                        odpowiedz(pisz, OdOdbiorcy::Pracuje, false).await?;
                    }
                }
                _ = sleep_until((slyszany + self.w.ust.cisza).into()) => {
                    tracing::info!(nr = %self.nr.krotko(), "nadawca zamilkł, zrywam próbę");
                    return None;
                }
                _ = t.cancelled() => return None,
            }
        }
    }

    async fn zainstaluj(self: Arc<Self>, spis: Vec<u8>, id: Suma) -> Result<Arc<Wersja>, BladPlikow> {
        // Osobne zadanie dokończy zmianę wersji także wtedy, gdy próba zniknie w połowie
        let zadanie = tokio::spawn(async move {
            let mut stan = self.stan.lock().await;
            if stan.skonczona || stan.koniec.is_some() || self.porzucony.is_cancelled() {
                return Err(BladPlikow::Nieznana);
            }
            let stara = stan.wersja.take();
            let straz = match &stara {
                Some(s) => Some(s.zapisy.clone().write_owned().await),
                None => None,
            };
            drop(stara);
            let o = self.clone();
            let nowa = spawn_blocking(move || {
                let _straz = straz;
                let json = rozpakuj(&spis).ok_or(BladPlikow::ZlySpis)?;
                o.zaloz(&json, &id)
            });
            let nowa = Arc::new(nowa.await.map_err(|_| BladPlikow::Dysk("program przerwał zapis".into()))??);
            stan.wersja = Some(nowa.clone());
            self.rundy.store(0, Relaxed);
            tracing::info!(nr = %self.nr.krotko(), wpisow = nowa.spis.wpisy.len(), "zaczynam odbierać paczkę");
            Ok(nowa)
        });
        zadanie.await.map_err(|_| BladPlikow::Dysk("program przerwał zapis".into()))?
    }

    /// Domykanie należy do paczki, a nie do połączenia. Kto przyjdzie w trakcie, dołącza do niego.
    async fn zacznij_koniec(self: &Arc<Self>, wersja: &Arc<Wersja>) -> watch::Receiver<Option<Wynik>> {
        let mut stan = self.stan.lock().await;
        if let Some(k) = &stan.koniec {
            return k.clone();
        }
        let (tx, rx) = watch::channel(None);
        stan.koniec = Some(rx.clone());
        drop(stan);
        let (o, v) = (self.clone(), wersja.clone());
        tokio::spawn(async move {
            let (wynik, gdzie) = match o.koncz(&v).await {
                Ok(Domkniete::Cala(g)) => (Wynik::Cala, Some(g)),
                Ok(Domkniete::Braki(b)) => (Wynik::Braki(b), None),
                Ok(Domkniete::Porzucona) => (Wynik::Blad, None),
                Err(e) => {
                    o.przerwij(e);
                    (Wynik::Blad, None)
                }
            };
            let mut stan = o.stan.lock().await;
            stan.koniec = None;
            if gdzie.is_some() {
                stan.skonczona = true;
                stan.wersja = None;
            }
            drop(stan);
            if let Some(gdzie) = gdzie {
                tracing::info!(nr = %o.nr.krotko(), rzeczy = gdzie.len(), "paczka jest na miejscu");
                o.w.powiedz(ZdarzeniePlikow::Odebrana { nr: o.nr, gdzie });
            }
            let _ = tx.send(Some(wynik));
        });
        rx
    }

    async fn koncz(self: &Arc<Self>, v: &Arc<Wersja>) -> Result<Domkniete, BladPlikow> {
        let _nikt_nie_pisze = v.zapisy.clone().write_owned().await;
        let brakuje = zamek(&v.mapa).brakuje();
        if !brakuje.is_empty() {
            return Ok(Domkniete::Braki(brakuje.into_iter().take(MAX_BRAKOW).collect()));
        }
        self.w.powiedz(ZdarzeniePlikow::Sprawdzam { nr: self.nr });
        let (o, w) = (self.clone(), v.clone());
        let blad = |_| BladPlikow::Dysk("program przerwał sprawdzanie".into());
        let zle = spawn_blocking(move || koniec::sprawdz(&w, &o.porzucony)).await.map_err(blad)?;
        if self.porzucony.is_cancelled() {
            return Ok(Domkniete::Porzucona);
        }
        if !zle.is_empty() {
            tracing::warn!(nr = %self.nr.krotko(), ile = zle.len(), "kawałki na dysku są inne, niż były");
            zamek(&v.mapa).zapomnij(&zle).map_err(|e| dysk(&e))?;
            let zapisane = v.uklad.bajty_z(|i| zamek(&v.mapa).suma(i).is_some());
            zamek(&v.licznik).zapisane = zapisane;
            if self.rundy.fetch_add(1, Relaxed) + 1 >= RUND {
                return Err(BladPlikow::Dysk("dysk nie oddaje tego, co na nim zapisano".into()));
            }
            return Ok(Domkniete::Braki(zle.into_iter().take(MAX_BRAKOW).collect()));
        }
        let (o, w) = (self.clone(), v.clone());
        let gdzie = spawn_blocking(move || koniec::domknij(&o, &w)).await.map_err(blad)?.map_err(|e| dysk(&e))?;
        zamek(&self.rezerwacja).take();
        Ok(match gdzie {
            Some(g) => Domkniete::Cala(g),
            None => Domkniete::Porzucona,
        })
    }

    pub async fn dane(self: &Arc<Self>, n: Naglowek, s: Strumien) {
        let Strumien { mut pisz, mut czytaj } = s;
        let t = match &*zamek(&self.proba) {
            Some((numer, t)) if *numer == n.proba => t.clone(),
            _ => return,
        };
        let Some(v) = self.stan.lock().await.wersja.clone().filter(|v| v.id == n.wersja) else { return };
        loop {
            let (k, dane, udzial) = select! {
                _ = t.cancelled() => return,
                k = nastepny(&mut czytaj, &v) => match k {
                    Ok(Some(k)) => k,
                    Ok(None) => {
                        let _ = pisz.shutdown().await;
                        return;
                    }
                    Err(_) => return,
                },
            };
            let straz = v.zapisy.clone().read_owned().await;
            if t.is_cancelled() {
                return;
            }
            let (o, w) = (self.clone(), v.clone());
            let wynik = spawn_blocking(move || {
                let _straz = straz;
                w.zapisz(&o, k, dane, udzial)
            });
            let odp = match wynik.await {
                Ok(Ok(true)) => ZAPISANY,
                Ok(Ok(false)) => {
                    tracing::warn!(nr = %self.nr.krotko(), "przekłamany kawałek, proszę jeszcze raz");
                    ZLA_SUMA
                }
                Ok(Err(e)) => return self.przerwij(e),
                Err(_) => return,
            };
            if pisz.write_all(&[odp]).await.is_err() {
                return;
            }
        }
    }

    /// Kończy wszystko, co się dzieje z paczką, i kasuje niedokończone dane. Gotowe pliki zostają.
    pub async fn porzuc(&self) {
        self.porzucony.cancel();
        let v = self.stan.lock().await.wersja.clone();
        let straz = match &v {
            Some(v) => Some(v.zapisy.clone().write_owned().await),
            None => None,
        };
        zamek(&self.rezerwacja).take();
        let (tmp, nr) = (self.tmp.clone(), self.nr);
        let _ = spawn_blocking(move || {
            let _straz = straz;
            if let Err(e) = usun_dane(&tmp, &nr) {
                tracing::warn!(nr = %nr.krotko(), kod = e.raw_os_error(), "nie mogę skasować resztek paczki");
            }
        })
        .await;
    }
}

enum Domkniete {
    Cala(Vec<PathBuf>),
    Braki(Vec<u32>),
    Porzucona,
}

type Pisz = Box<dyn tokio::io::AsyncWrite + Send + Sync + Unpin>;
type Czytaj = Box<dyn tokio::io::AsyncRead + Send + Sync + Unpin>;

async fn odpowiedz(pisz: &mut Pisz, o: OdOdbiorcy, ostatnia: bool) -> Option<()> {
    pisz.write_all(&o.bajty()).await.ok()?;
    if ostatnia {
        pisz.shutdown().await.ok()?;
    }
    Some(())
}

async fn czekaj(k: Option<&mut watch::Receiver<Option<Wynik>>>) -> Wynik {
    let Some(k) = k else { return std::future::pending().await };
    match k.wait_for(|w| w.is_some()).await {
        Ok(w) => w.clone().unwrap_or(Wynik::Blad),
        Err(_) => Wynik::Blad,
    }
}

/// `None`: nadawca porządnie skończył strumień.
async fn nastepny(czytaj: &mut Czytaj, w: &Arc<Wersja>) -> io::Result<Option<(Kawalek, Vec<u8>, WDrodze)>> {
    let Some(k) = Kawalek::czytaj(czytaj).await? else { return Ok(None) };
    let u = &w.uklad;
    let pelna = u.dlugosc(k.numer) as u32;
    if k.numer >= u.kawalkow() || (k.spakowany && k.dlugosc >= pelna) || (!k.spakowany && k.dlugosc != pelna) {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut udzial = WDrodze { wersja: w.clone(), ile: 0 };
    let po_rozpakowaniu = |ile: usize| u64::from(pelna) * ile as u64 / u64::from(k.dlugosc.max(1));
    let dane = dokladnie(czytaj, k.dlugosc as usize, |ile| udzial.doszlo(po_rozpakowaniu(ile))).await?;
    Ok(Some((k, dane, udzial)))
}

/// Do dziennika. Zdanie dla człowieka mogłoby mieć nazwę pliku.
fn rodzaj(b: &BladPlikow) -> &'static str {
    match b {
        BladPlikow::Droga(_) => "droga",
        BladPlikow::Nieznana => "nieznana",
        BladPlikow::BrakMiejsca => "brak miejsca",
        BladPlikow::ZaDuzo => "za dużo",
        BladPlikow::Zrodlo(_) => "źródło",
        BladPlikow::ZlySpis => "zły spis",
        BladPlikow::Dysk(_) => "dysk",
        BladPlikow::Chmura(_) => "chmura",
        BladPlikow::Zmienia(_) => "zmienia się",
        BladPlikow::Wieksza => "większa",
    }
}

fn krotka(n: &str) -> bool {
    n.as_bytes().windows(2).any(|z| z[0] == b'~' && z[1].is_ascii_digit())
}

fn dwie_nazwy(e: io::Error) -> BladPlikow {
    match e.kind() {
        io::ErrorKind::AlreadyExists => BladPlikow::Dysk("dwie nazwy w paczce ten dysk uznaje za jedną".into()),
        _ => dysk(&e),
    }
}

impl Wersja {
    fn brakuje_na_dysku(&self) -> u64 {
        let pliki = self.spis.wpisy.iter().zip(&self.utworzone);
        pliki.filter(|(_, u)| !u.load(Relaxed)).map(|(w, _)| na_dysku(w.bajty.unwrap_or(0))).fold(0, u64::saturating_add)
    }

    /// Razem z tym, co dopiero leci: kawałek ma 4 MiB, a domowe łącze niesie go kilka sekund.
    fn zrobione(&self) -> u64 {
        let l = zamek(&self.licznik);
        l.zapisane.saturating_add(l.w_drodze).min(self.uklad.razem)
    }

    /// `false`: treść nie zgadza się z sumą albo nie daje się rozpakować. Wtedy nic nie zapisujemy.
    fn zapisz(&self, o: &Odbior, k: Kawalek, dane: Vec<u8>, udzial: WDrodze) -> Result<bool, BladPlikow> {
        let pelna = self.uklad.dlugosc(k.numer);
        let dane = if k.spakowany {
            // Rozpakowanie nigdy nie zajmie więcej, niż kawałek ma mieć
            match zstd::bulk::Decompressor::new().and_then(|mut d| d.decompress(&dane, pelna)) {
                Ok(d) => d,
                Err(_) => return Ok(false),
            }
        } else {
            dane
        };
        if dane.len() != pelna || blake3::hash(&dane).as_bytes() != &k.suma {
            return Ok(false);
        }
        if zamek(&self.mapa).suma(k.numer) == Some(k.suma) {
            return Ok(true);
        }
        let mut reszta = &dane[..];
        for c in self.uklad.czesci(k.numer) {
            let (tu, dalej) = reszta.split_at(c.ile);
            self.zapisz_czesc(o, &c, tu).map_err(|e| dysk(&e))?;
            reszta = dalej;
        }
        let mut mapa = zamek(&self.mapa);
        let nowy = mapa.suma(k.numer).is_none();
        mapa.dopisz(k.numer, k.suma).map_err(|e| dysk(&e))?;
        if nowy {
            udzial.zapisany(pelna as u64);
        }
        Ok(true)
    }

    fn zapisz_czesc(&self, o: &Odbior, c: &Czesc, dane: &[u8]) -> io::Result<()> {
        let p = self.katalog.join(&self.sciezki[c.wpis]);
        let bajty = self.spis.wpisy[c.wpis].bajty.unwrap_or(0);
        let caly = dane.len() as u64 == bajty;
        ponawiaj(o.przeszkody(), || {
            #[cfg(test)]
            o.w.ust.udaj_pelny_dysk()?;
            let mut f = OpenOptions::new().write(true).create(true).truncate(caly).open(&p)?;
            if caly {
                f.write_all(dane)?;
            } else {
                if f.metadata()?.len() != bajty {
                    // Od razu zajmuje całe miejsce, więc dysk nie skończy się w połowie pliku
                    f.set_len(bajty)?;
                }
                let (mut od, mut d) = (c.od, dane);
                while !d.is_empty() {
                    let n = f.seek_write(d, od)?;
                    if n == 0 {
                        return Err(io::ErrorKind::WriteZero.into());
                    }
                    (od, d) = (od + n as u64, &d[n..]);
                }
            }
            f.sync_data()
        })?;
        // Rezerwacja maleje dopiero, gdy Windows liczy już ten plik jako zajęty, i tylko raz na plik
        if !self.utworzone[c.wpis].swap(true, Relaxed) {
            o.zajete(bajty);
        }
        Ok(())
    }

    /// Czyta kawałek z dysku i porównuje z tym, co było przy odbiorze.
    pub fn zgodny(&self, i: u32) -> bool {
        let Some(suma) = zamek(&self.mapa).suma(i) else { return false };
        let mut h = blake3::Hasher::new();
        let mut b = vec![];
        for c in self.uklad.czesci(i) {
            b.resize(c.ile, 0);
            let odczyt = File::open(self.katalog.join(&self.sciezki[c.wpis])).and_then(|f| crate::zrodlo::czytaj_od(&f, c.od, &mut b));
            if odczyt.is_err() {
                return false;
            }
            h.update(&b);
        }
        h.finalize().as_bytes() == &suma
    }

    /// Nazwy z samego wierzchu, w kolejności spisu.
    pub fn wierzch(&self) -> Vec<String> {
        let mut byly = HashSet::new();
        self.spis
            .wierzch()
            .filter_map(|i| self.sciezki[i].to_str().map(str::to_owned))
            .filter(|n| byly.insert(n.clone()))
            .collect()
    }
}

#[cfg(test)]
mod testy {
    use super::*;
    use crate::spis::{Wpis, testy::wpis};

    /// Zapowiedź przechodzi przez silnik, który przycina nazwę do pokazania. `zapowiedziana` to nazwa od nadawcy.
    fn wchodzi(wpisy: Vec<Wpis>, zapowiedziana: &str) -> bool {
        let spis = Spis { stemple: String::new(), wpisy };
        let p = Paczka { nr: Nr::losowy(), nazwa: nazwa_pliku(zapowiedziana), plikow: spis.plikow(), bajty: spis.bajty().unwrap(), do_pytania: None };
        zgodny(&spis, &p)
    }

    #[test]
    fn na_dysk_wchodzi_to_co_bylo_na_karcie() {
        let plik = |n: &str| wpis(0, n, Some(5));
        let dlugi = format!("{}.pdf", "ż".repeat(200));
        // Po dopisaniu podkreślnika ma 121 znaków, więc drugie przycięcie zmieniłoby ją jeszcze raz
        let zastrzezona = format!("CON.{}", "a".repeat(200));
        for n in ["raport.pdf", "aux.txt", "faktura\u{202e}fdp.exe", "kropka.", " ", &dlugi, &zastrzezona] {
            assert!(wchodzi(vec![plik(n)], n), "uczciwa paczka odrzucona: {n:?}");
        }
        assert!(wchodzi(vec![wpis(0, "zdjęcia", None), wpis(1, "a.jpg", Some(5)), wpis(1, "b.jpg", Some(5))], "zdjęcia"));
        let kilka = || vec![plik(&dlugi), wpis(0, "folder", None), wpis(2, "c", Some(1)), plik("b.txt")];
        assert!(wchodzi(kilka(), &nazwy::paczki(&dlugi, 3)));

        assert!(!wchodzi(vec![plik("raport.exe")], "raport.pdf"));
        // Końcówka schowana za długą nazwą, także wtedy, gdy nadawca sam zapowiada to, co chce pokazać
        let (odstepy, litery) = (format!("raport.pdf{}.exe", " ".repeat(120)), format!("{}.pdf", "a".repeat(116)));
        for (n, udaje) in [(odstepy.clone(), "raport.pdf"), (format!("{litery}.exe"), &*litery)] {
            assert!(nazwa_pliku(&n).ends_with(".exe"), "karta nie mówi, że to program: {}", nazwa_pliku(&n));
            assert!(wchodzi(vec![plik(&n)], &n) && !wchodzi(vec![plik(&n)], udaje));
        }
        // Zgody z bazy 0.1.1, która ucinała nazwę do 120 znaków
        let zgoda = |n: &str| Paczka { nr: Nr::losowy(), nazwa: n.into(), plikow: 9, bajty: 99, do_pytania: None };
        let spis = |wpisy| Spis { stemple: String::new(), wpisy };
        for (n, stara) in [(&dlugi, "ż".repeat(120)), (&zastrzezona, format!("_CON.{}", "a".repeat(116))), (&"b".repeat(110), "b".repeat(110))] {
            assert!(zgodny(&spis(vec![plik(n)]), &zgoda(&stara)), "zgoda sprzed aktualizacji przepadła: {n}");
        }
        assert!(zgodny(&spis(kilka()), &zgoda(&"ż".repeat(120))));
        assert!(!zgodny(&spis(vec![plik("inny.pdf")]), &zgoda(&"ż".repeat(120))) && !zgodny(&spis(vec![plik(&odstepy)]), &zgoda("raport.pdf")));
        assert!(!wchodzi(vec![wpis(0, "raport.pdf", None), wpis(1, "wirus.exe", Some(5)), wpis(0, "drugi.exe", Some(5))], "raport.pdf"));
        assert!(!wchodzi(vec![plik("a.txt"), plik("b.txt")], "a.txt"), "karta przemilczała drugi plik");

        // Nazwa się zgadza, a reszta zgody nie
        let zgoda = Paczka { nr: Nr::losowy(), nazwa: "zdjęcia".into(), plikow: 1, bajty: 10, do_pytania: None };
        let spis = |pliki: &[u64]| Spis {
            stemple: String::new(),
            wpisy: std::iter::once(wpis(0, "zdjęcia", None)).chain(pliki.iter().map(|b| wpis(1, "a.jpg", Some(*b)))).collect(),
        };
        let w: Vec<_> = [&[10][..], &[11], &[1, 1], &[u64::MAX, 2]].map(|p| zgodny(&spis(p), &zgoda)).into();
        assert_eq!(w, [true, false, false, false]);
    }

    #[test]
    fn folderow_nie_moze_byc_dowolnie_duzo() {
        let foldery = |ile: usize| std::iter::once(wpis(0, "projekt", None)).chain((1..ile).map(|i| wpis(1, &format!("{i}"), None))).collect();
        assert!(wchodzi(foldery(40_000), "projekt"));
        assert!(!wchodzi(foldery(150_000), "projekt"));
    }
}
