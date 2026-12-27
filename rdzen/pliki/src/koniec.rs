//! Domknięcie paczki: sumy całości, puste pliki, oznaczenie „z internetu”, daty i na końcu właściwe nazwy.
//!
//! `koniec` w folderze stanu to dopisywany dziennik: najpierw „ta rzecz dostanie taką nazwę”, dopiero potem zmiana nazwy.
//! Po padnięciu wiadomo więc, że rzecz, której nie ma już w folderze danych, jest pod zapisaną nazwą.

use std::{
    collections::{HashMap, HashSet},
    fs::{self, File, FileTimes, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use windows_sys::Win32::Foundation::{ERROR_INVALID_NAME, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED};
use wspolne::Nr;

use crate::{
    bledy::{chwilowy, ponawiaj},
    mapa::zapisz_trwale,
    nazwy,
    odbior::{Odbior, Wersja, usun_dane},
    windows::{ludzka, przenies},
    zamek,
};

/// Sprawdzona paczka jest już cała, więc na zajęty plik warto poczekać dłużej, zamiast ściągać ją od nowa.
const PRZENOSZENIE: Duration = Duration::from_secs(600);
/// Tyle nazw zapisujemy w dzienniku jednym zrzutem na dysk.
const PARTIA: usize = 64;
/// Większe paczki dostają oznaczenia bez zrzutu na dysk przy każdym pliku, bo trwałoby to minutami.
const TRWALE_OZNACZENIA: usize = 2000;

#[derive(Serialize, Deserialize, Default)]
struct Linia {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    z: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    na: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    koniec: bool,
    /// Pierwsza linia dziennika. Bez niej zaczęła go wersja 0.1.1, która inaczej układała nazwy takie jak „strona.url”.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    nowe_nazwy: bool,
}

fn rownolegle(ile: usize, stop: &CancellationToken, f: impl Fn(usize) -> io::Result<()> + Sync) -> io::Result<()> {
    let nastepny = AtomicUsize::new(0);
    let blad = Mutex::new(None);
    let watkow = std::thread::available_parallelism().map_or(1, |n| n.get()).min(4).min(ile);
    std::thread::scope(|s| {
        for _ in 0..watkow {
            s.spawn(|| {
                loop {
                    let i = nastepny.fetch_add(1, Relaxed);
                    if i >= ile || stop.is_cancelled() || zamek(&blad).is_some() {
                        return;
                    }
                    if let Err(e) = f(i) {
                        zamek(&blad).get_or_insert(e);
                    }
                }
            });
        }
    });
    blad.into_inner().unwrap_or_else(|e| e.into_inner()).map_or(Ok(()), Err)
}

/// Numery kawałków, które na dysku nie zgadzają się ze swoją sumą.
pub fn sprawdz(v: &Wersja, stop: &CancellationToken) -> Vec<u32> {
    let zle = Mutex::new(vec![]);
    let _ = rownolegle(v.uklad.kawalkow() as usize, stop, |i| {
        if !v.zgodny(i as u32) {
            zamek(&zle).push(i as u32);
        }
        Ok(())
    });
    let mut zle = zle.into_inner().unwrap_or_else(|e| e.into_inner());
    zle.sort_unstable();
    zle
}

/// `None`: paczkę w międzyczasie porzucono.
pub fn domknij(o: &Odbior, v: &Wersja) -> io::Result<Option<Vec<PathBuf>>> {
    let pliki: Vec<usize> = v.spis.wpisy.iter().enumerate().filter(|(_, w)| w.bajty.is_some()).map(|(i, _)| i).collect();
    let bez_strumieni = AtomicBool::new(false);
    let trwale = pliki.len() <= TRWALE_OZNACZENIA;
    rownolegle(pliki.len(), &o.porzucony, |i| {
        let i = pliki[i];
        let (p, w) = (v.katalog.join(&v.sciezki[i]), &v.spis.wpisy[i]);
        ponawiaj(o.przeszkody(), || {
            if w.bajty == Some(0) {
                File::create(&p)?;
            }
            if !bez_strumieni.load(Relaxed) {
                match oznacz(&p, trwale) {
                    Err(e) if nie_umie_strumieni(&e) => bez_strumieni.store(true, Relaxed),
                    w => w?,
                }
            }
            // Oznaczenie zmienia datę pliku, więc data idzie na końcu
            match czas(w.czas) {
                Some(t) => OpenOptions::new().write(true).open(&p)?.set_times(FileTimes::new().set_modified(t)),
                None => Ok(()),
            }
        })
    })?;
    if bez_strumieni.load(Relaxed) {
        tracing::info!(nr = %o.nr.krotko(), "ten dysk nie zna oznaczenia „z internetu”, pliki są bez niego");
    }
    let mut poczatek = serde_json::to_vec(&Linia { nowe_nazwy: true, ..Linia::default() })?;
    poczatek.push(b'\n');
    zapisz_trwale(&o.stan_folder.join("koniec"), &poczatek)?;
    przenies_wszystko(o, v, &v.wierzch(), HashMap::new())
}

/// Po restarcie. `None`: do zmiany nazw jeszcze nie doszło albo zaczęła ją wersja 0.1.1 pod nazwami, których już nie dajemy.
pub fn wznow(o: &Odbior, v: &Wersja) -> io::Result<Option<Vec<PathBuf>>> {
    let dziennik = match fs::read(o.stan_folder.join("koniec")) {
        Ok(d) => d,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let mut plan = HashMap::new();
    let mut dobre = vec![];
    let (mut skonczone, mut nowe_nazwy) = (false, false);
    // Zanik prądu mógł uciąć ostatnią linię
    for l in dziennik.split_inclusive(|b| *b == b'\n').filter(|l| l.ends_with(b"\n")) {
        let Ok(x) = serde_json::from_slice::<Linia>(l) else { break };
        dobre.extend(l);
        skonczone |= x.koniec;
        nowe_nazwy |= x.nowe_nazwy;
        if !x.z.is_empty() {
            plan.insert(x.z, x.na);
        }
    }
    if skonczone {
        let wierzch = if nowe_nazwy { v.wierzch() } else { v.spis.wierzch_0_1_1().ok_or(io::ErrorKind::InvalidData)? };
        let _ = usun_dane(&o.tmp, &o.nr);
        let cel = ludzka(&o.cel);
        return Ok(Some(wierzch.iter().filter_map(|n| plan.get(n)).map(|n| cel.join(n)).collect()));
    }
    if !nowe_nazwy && v.spis.inaczej_niz_0_1_1() {
        return Ok(None);
    }
    tracing::info!(nr = %o.nr.krotko(), "kończę zmianę nazw po restarcie");
    zapisz_trwale(&o.stan_folder.join("koniec"), &dobre)?;
    przenies_wszystko(o, v, &v.wierzch(), plan)
}

fn przenies_wszystko(o: &Odbior, v: &Wersja, wierzch: &[String], plan: HashMap<String, String>) -> io::Result<Option<Vec<PathBuf>>> {
    let mut dziennik = OpenOptions::new().create(true).append(true).open(o.stan_folder.join("koniec"))?;
    let mut dopisz = |linie: &[Linia]| {
        let mut b = vec![];
        for l in linie {
            serde_json::to_writer(&mut b, l)?;
            b.push(b'\n');
        }
        dziennik.write_all(&b)?;
        dziennik.sync_data()
    };
    let mut gdzie = Vec::with_capacity(wierzch.len());
    for partia in wierzch.chunks(PARTIA) {
        let mut zajete = HashSet::new();
        let mut nazwy_partii: Vec<(&String, String, bool)> = vec![];
        for n in partia {
            let zostalo = fs::symlink_metadata(v.katalog.join(n)).is_ok();
            match plan.get(n).filter(|_| !zostalo) {
                Some(na) => nazwy_partii.push((n, na.clone(), true)),
                None => {
                    let na = wolna(&o.cel, n, 1, &mut zajete, &o.nr);
                    nazwy_partii.push((n, na, false));
                }
            }
        }
        let linie = nazwy_partii.iter().filter(|(.., juz)| !juz);
        dopisz(&linie.map(|(z, na, _)| Linia { z: z.to_string(), na: na.clone(), ..Linia::default() }).collect::<Vec<_>>())?;
        for (z, mut na, juz) in nazwy_partii {
            let koniec = Instant::now() + PRZENOSZENIE;
            let mut czeka = !juz;
            while czeka {
                if o.porzucony.is_cancelled() {
                    return Ok(None);
                }
                match przenies(&v.katalog.join(z), &o.cel.join(&na), Duration::from_secs(1)) {
                    Ok(()) => czeka = false,
                    // Ktoś zajął tę nazwę ułamek sekundy temu
                    Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                        na = wolna(&o.cel, z, 2, &mut zajete, &o.nr);
                        dopisz(&[Linia { z: z.clone(), na: na.clone(), ..Linia::default() }])?;
                    }
                    Err(e) if chwilowy(&e) && Instant::now() < koniec => {}
                    Err(e) => return Err(e),
                }
            }
            gdzie.push(ludzka(&o.cel).join(na));
        }
    }
    dopisz(&[Linia { koniec: true, ..Linia::default() }])?;
    if let Err(e) = usun_dane(&o.tmp, &o.nr) {
        tracing::warn!(nr = %o.nr.krotko(), kod = e.raw_os_error(), "pusty folder roboczy zostaje do następnego startu");
    }
    Ok(Some(gdzie))
}

/// Pierwsza nazwa, której nie ma jeszcze ani na dysku, ani w tej samej partii.
fn wolna(cel: &Path, nazwa: &str, od: u32, zajete: &mut HashSet<String>, nr: &Nr) -> String {
    (od..10_000)
        .map(|k| nazwy::z_numerem(nazwa, k))
        .find(|n| fs::symlink_metadata(cel.join(n)).is_err() && zajete.insert(nazwy::zlozona(n)))
        .unwrap_or_else(|| nazwy::z_dopiskiem(nazwa, &format!(" ({})", nr.krotko())))
}

fn oznacz(p: &Path, trwale: bool) -> io::Result<()> {
    let mut n = p.as_os_str().to_owned();
    n.push(":Zone.Identifier");
    let mut f = File::create(n)?;
    f.write_all(b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
    if trwale { f.sync_data() } else { Ok(()) }
}

/// Pendrive z FAT32 albo exFAT ma tylko zwykłą treść plików.
fn nie_umie_strumieni(e: &io::Error) -> bool {
    matches!(e.raw_os_error().map(|k| k as u32), Some(ERROR_INVALID_NAME | ERROR_INVALID_PARAMETER | ERROR_NOT_SUPPORTED))
}

/// Data od nadawcy. Przekręcone, sprzed 1980 i po 2100 pomijamy.
fn czas(t: u64) -> Option<SystemTime> {
    const DO_1970: u64 = 116_444_736_000_000_000;
    let dobra = (119_600_064_000_000_000..157_469_184_000_000_000).contains(&t);
    dobra.then(|| UNIX_EPOCH + Duration::from_nanos((t - DO_1970) * 100))
}
