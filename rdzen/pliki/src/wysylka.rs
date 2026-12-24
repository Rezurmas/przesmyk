//! Strona nadawcy.
//!
//! Najpierw strumień sterujący, którym odbiorca mówi, co już ma. Potem do czterech strumieni danych, na każdym najwyżej
//! dwa niepotwierdzone kawałki. Każda usterka sieci kończy próbę z [`BladPlikow::Droga`], a silnik zacznie następną,
//! która pominie to, co odbiorca ma już na dysku.

use std::{
    collections::{HashMap, VecDeque},
    io,
    sync::{Arc, Mutex},
    time::Instant,
};

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    select,
    sync::{Notify, OwnedSemaphorePermit, Semaphore, mpsc},
    task::{JoinSet, spawn_blocking},
    time::{interval, sleep_until, timeout},
};
use wspolne::{
    Nr,
    styki::{BladPlikow, BladSieci, Kanal, Strumien, ZdarzeniePlikow},
};

use crate::{
    Wnetrze,
    postep::Miernik,
    protokol::{Kawalek, Naglowek, OdNadawcy, OdOdbiorcy, Rodzaj, ZAPISANY, ZLA_SUMA},
    windows::Czuwanie,
    zamek,
    zrodlo::{Odczyt, Zrodlo},
};

/// Tyle razy z rzędu plik może się zmienić w trakcie, zanim się poddamy.
const ZMIAN: usize = 5;
/// Tyle razy ten sam kawałek może dojść przekłamany. Sieć sama pilnuje sum, więc to już zepsuta pamięć albo dysk.
const PRZEKLAMAN: u32 = 3;
/// Niepotwierdzonych kawałków na strumień. Jeden czeka na dysk, drugi już leci.
const W_LOCIE: usize = 2;

fn droga() -> Odczyt {
    Odczyt::Blad(BladPlikow::Droga(BladSieci::BrakDrogiWprost))
}

fn siec(_: io::Error) -> Odczyt {
    droga()
}

pub async fn wyslij(w: &Arc<Wnetrze>, nr: Nr, kanal: Arc<dyn Kanal>) -> Result<(), BladPlikow> {
    let mut zr = w.zrodlo(nr).await?;
    let _czuwanie = Czuwanie::nowe();
    let mut ostatnia = String::new();
    for _ in 0..ZMIAN {
        let nazwa = match proba(w, nr, &zr, &kanal).await {
            Ok(()) => return Ok(()),
            Err(Odczyt::Blad(e)) => return Err(e),
            Err(Odczyt::Zmiana(n)) => n,
        };
        let (stare, k) = (zr.clone(), w.ust.kawalek);
        let nowe = spawn_blocking(move || stare.odswiez(k)).await.map_err(|_| BladPlikow::Zrodlo(nazwa.clone()))??;
        let nowe = Arc::new(nowe);
        if nowe.wersja != zr.wersja {
            tracing::info!(nr = %nr.krotko(), "źródło zmieniło się w trakcie, paczka idzie od nowa");
            w.zapamietaj_zrodlo(nr, nowe.clone()).await?;
            let powod = format!("„{nazwa}” zmienił się w trakcie wysyłania, więc idzie od nowa.");
            w.powiedz(ZdarzeniePlikow::OdNowa { nr, powod });
        }
        zr = nowe;
        ostatnia = nazwa;
    }
    Err(BladPlikow::Zmienia(ostatnia))
}

#[derive(Default)]
struct Kolejka {
    stan: Mutex<(VecDeque<u32>, bool)>,
    sygnal: Notify,
}

impl Kolejka {
    fn dodaj(&self, k: impl IntoIterator<Item = u32>) {
        zamek(&self.stan).0.extend(k);
        self.sygnal.notify_waiters();
    }
    fn oddaj(&self, i: u32) {
        zamek(&self.stan).0.push_front(i);
        self.sygnal.notify_one();
    }
    fn zamknij(&self) {
        zamek(&self.stan).1 = true;
        self.sygnal.notify_waiters();
    }
    /// `None`: nic już nie będzie potrzebne.
    async fn nastepny(&self) -> Option<u32> {
        loop {
            let sygnal = self.sygnal.notified();
            tokio::pin!(sygnal);
            sygnal.as_mut().enable();
            {
                let mut s = zamek(&self.stan);
                if s.1 {
                    return None;
                }
                if let Some(i) = s.0.pop_front() {
                    return Some(i);
                }
            }
            sygnal.await;
        }
    }
}

async fn proba(w: &Arc<Wnetrze>, nr: Nr, zr: &Arc<Zrodlo>, kanal: &Arc<dyn Kanal>) -> Result<(), Odczyt> {
    let Strumien { mut pisz, mut czytaj } = kanal.otworz().await.map_err(|e| Odczyt::Blad(e.into()))?;
    let numer_proby: u64 = rand::random();
    let naglowek = Naglowek { rodzaj: Rodzaj::Sterujacy, nr, proba: numer_proby, wersja: zr.wersja };
    pisz.write_all(&naglowek.bajty()).await.map_err(siec)?;

    let mut czytnik = JoinSet::new();
    let (tx, mut wiadomosci) = mpsc::channel(16);
    czytnik.spawn(async move {
        while let Ok(m) = OdOdbiorcy::czytaj(&mut czytaj).await {
            if tx.send(m).await.is_err() {
                break;
            }
        }
    });
    match rozmowa(w, zr, kanal, naglowek, &mut pisz, &mut wiadomosci).await {
        // Odbiorca zamyka strumienie zaraz po swoim ostatnim słowie, więc nasz zapis mógł paść, zanim je odczytaliśmy
        Err(Odczyt::Blad(b @ BladPlikow::Droga(_))) => {
            timeout(w.ust.naglowek, ostatnie_slowo(&mut wiadomosci)).await.ok().flatten().unwrap_or(Err(b.into()))
        }
        wynik => wynik,
    }
}

async fn ostatnie_slowo(wiadomosci: &mut mpsc::Receiver<OdOdbiorcy>) -> Option<Result<(), Odczyt>> {
    loop {
        match wiadomosci.recv().await? {
            OdOdbiorcy::Cala => return Some(Ok(())),
            OdOdbiorcy::Nieznana => return Some(Err(BladPlikow::Nieznana.into())),
            OdOdbiorcy::ZlySpis => return Some(Err(BladPlikow::ZlySpis.into())),
            _ => {}
        }
    }
}

async fn rozmowa(
    w: &Arc<Wnetrze>,
    zr: &Arc<Zrodlo>,
    kanal: &Arc<dyn Kanal>,
    naglowek: Naglowek,
    pisz: &mut (impl AsyncWriteExt + Unpin),
    wiadomosci: &mut mpsc::Receiver<OdOdbiorcy>,
) -> Result<(), Odczyt> {
    let nr = naglowek.nr;
    let kolejka = Arc::new(Kolejka::default());
    let mut pracownicy: JoinSet<Result<(), Odczyt>> = JoinSet::new();
    let (tx_gotowe, mut gotowe) = mpsc::unbounded_channel();
    let mut miernik = Miernik::nowy(nr, zr.uklad.razem);
    let mut zostalo = 0usize;
    let mut bicie = interval(w.ust.bicie);
    let mut slyszany = Instant::now();
    loop {
        select! {
            m = wiadomosci.recv() => {
                slyszany = Instant::now();
                let lista = match m {
                    // Koniec strumienia bez słowa „cała” to nigdy nie jest sukces
                    None => return Err(droga()),
                    Some(OdOdbiorcy::Nieznana) => return Err(BladPlikow::Nieznana.into()),
                    Some(OdOdbiorcy::ZlySpis) => return Err(BladPlikow::ZlySpis.into()),
                    Some(OdOdbiorcy::Cala) => {
                        kolejka.zamknij();
                        let _ = pisz.shutdown().await;
                        let _ = timeout(w.ust.naglowek, async { while pracownicy.join_next().await.is_some() {} }).await;
                        return Ok(());
                    }
                    Some(OdOdbiorcy::DajSpis) => {
                        let zr = zr.clone();
                        let spis = spawn_blocking(move || crate::spis::spakuj(&zr.json)).await.map_err(|_| droga())?;
                        let spis = spis.map_err(|e| crate::bledy::dysk(&e))?;
                        pisz.write_all(&OdNadawcy::Spis(spis).bajty()).await.map_err(siec)?;
                        continue;
                    }
                    Some(OdOdbiorcy::Mapa(m)) => {
                        let ma = |i: u32| m.get(i as usize / 8).is_some_and(|b| b & (1 << (i % 8)) != 0);
                        w.powiedz(miernik.zdarzenie(zr.uklad.bajty_z(ma), Instant::now()));
                        (0..zr.uklad.kawalkow()).filter(|i| !ma(*i)).collect::<Vec<_>>()
                    }
                    Some(OdOdbiorcy::Braki(b)) => {
                        tracing::warn!(nr = %nr.krotko(), ile = b.len(), "odbiorca prosi o kawałki jeszcze raz");
                        b.into_iter().filter(|i| *i < zr.uklad.kawalkow()).collect()
                    }
                    Some(OdOdbiorcy::Postep(z)) => {
                        w.powiedz(miernik.zdarzenie(z.min(zr.uklad.razem), Instant::now()));
                        continue;
                    }
                    Some(OdOdbiorcy::Pracuje) => continue,
                };
                zostalo = lista.len();
                if zostalo == 0 {
                    koniec(w, nr, pisz).await?;
                    continue;
                }
                kolejka.dodaj(lista);
                while pracownicy.len() < w.ust.strumieni.min(zostalo) {
                    let n = Naglowek { rodzaj: Rodzaj::Dane, ..naglowek };
                    pracownicy.spawn(pracownik(zr.clone(), kanal.clone(), n, kolejka.clone(), tx_gotowe.clone()));
                }
            }
            Some(()) = gotowe.recv() => {
                zostalo = zostalo.saturating_sub(1);
                if zostalo == 0 {
                    koniec(w, nr, pisz).await?;
                }
            }
            Some(p) = pracownicy.join_next() => p.map_err(|_| droga())??,
            _ = bicie.tick() => pisz.write_all(&OdNadawcy::Pracuje.bajty()).await.map_err(siec)?,
            _ = sleep_until((slyszany + w.ust.cisza).into()) => {
                tracing::info!(nr = %nr.krotko(), "odbiorca zamilkł, zrywam próbę");
                return Err(droga());
            }
        }
    }
}

async fn koniec(w: &Wnetrze, nr: Nr, pisz: &mut (impl AsyncWriteExt + Unpin)) -> Result<(), Odczyt> {
    pisz.write_all(&OdNadawcy::Koniec.bajty()).await.map_err(siec)?;
    w.powiedz(ZdarzeniePlikow::Sprawdzam { nr });
    Ok(())
}

/// Jeden strumień danych: bierze kawałki z kolejki, dopóki próba trwa.
async fn pracownik(
    zr: Arc<Zrodlo>,
    kanal: Arc<dyn Kanal>,
    naglowek: Naglowek,
    kolejka: Arc<Kolejka>,
    gotowe: mpsc::UnboundedSender<()>,
) -> Result<(), Odczyt> {
    let Strumien { mut pisz, mut czytaj } = kanal.otworz().await.map_err(|e| Odczyt::Blad(e.into()))?;
    pisz.write_all(&naglowek.bajty()).await.map_err(siec)?;
    let okno = Arc::new(Semaphore::new(W_LOCIE));
    let (tx, mut rx) = mpsc::unbounded_channel::<(u32, OwnedSemaphorePermit)>();
    let pisanie = async {
        // Kanał z numerami musi zniknąć razem z tym blokiem, inaczej czytanie potwierdzeń nigdy się nie skończy
        let tx = tx;
        loop {
            let Ok(miejsce) = okno.clone().acquire_owned().await else { return Err(droga()) };
            let Some(i) = kolejka.nastepny().await else { break };
            let zr = zr.clone();
            let (k, dane) = spawn_blocking(move || przygotuj(&zr, i)).await.map_err(|_| droga())??;
            pisz.write_all(&k.bajty()).await.map_err(siec)?;
            pisz.write_all(&dane).await.map_err(siec)?;
            if tx.send((i, miejsce)).is_err() {
                return Err(droga());
            }
        }
        pisz.shutdown().await.map_err(siec)
    };
    let potwierdzenia = async {
        let mut zle: HashMap<u32, u32> = HashMap::new();
        while let Some((i, miejsce)) = rx.recv().await {
            match czytaj.read_u8().await.map_err(siec)? {
                ZAPISANY => {
                    let _ = gotowe.send(());
                }
                ZLA_SUMA => {
                    let ile = zle.entry(i).or_default();
                    *ile += 1;
                    if *ile >= PRZEKLAMAN {
                        return Err(BladPlikow::Dysk("treść zmienia się po drodze, sprawdź pamięć komputera".into()).into());
                    }
                    kolejka.oddaj(i);
                }
                _ => return Err(droga()),
            }
            drop(miejsce);
        }
        let _ = czytaj.read(&mut [0]).await;
        Ok(())
    };
    tokio::try_join!(pisanie, potwierdzenia).map(|_| ())
}

fn przygotuj(zr: &Zrodlo, i: u32) -> Result<(Kawalek, Vec<u8>), Odczyt> {
    let d = zr.kawalek(i)?;
    let suma = *blake3::hash(&d).as_bytes();
    let spakowane = zstd::bulk::compress(&d, 1).ok().filter(|s| s.len() + 64 <= d.len() / 100 * 95);
    let (spakowany, dane) = match spakowane {
        Some(s) => (true, s),
        None => (false, d),
    };
    Ok((Kawalek { numer: i, spakowany, dlugosc: dane.len() as u32, suma }, dane))
}
