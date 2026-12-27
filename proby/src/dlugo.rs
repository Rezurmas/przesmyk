//! Długie połączenie: dwa programy połączone godzinami, od czasu do czasu pytanie, a co jakiś czas jeden z nich zasypia.
//! Sen to zatrzymany proces. Stoi jak program w uśpionym komputerze, a zegar idzie dalej.

use std::{
    ops::Range,
    os::windows::io::RawHandle,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, Result, ensure};
use proby::Swiat;
use rand::{Rng, SeedableRng, rngs::StdRng};
use tokio::{task::spawn_blocking, time::sleep};

use crate::{
    nadzorca::{Program, para, porownaj, w_swiecie, zamknij},
    rozmowa::{Licznik, Rozmowca, tresc},
};

const PYTANIE_CO_S: Range<u64> = 2..40;
const SEN_CO_S: Range<u64> = 240..900;
/// Od drzemki, której nikt nie zauważa, po taką, po której wszystkie połączenia są już martwe.
const SEN_TRWA_S: Range<u64> = 5..100;
/// Tyle najdłużej po obudzeniu czeka pytanie zadane w czasie snu.
const PO_OBUDZENIU: Duration = Duration::from_secs(10);
const WZROST_MB: usize = 40;

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtSuspendProcess(proces: RawHandle) -> i32;
    fn NtResumeProcess(proces: RawHandle) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32GetProcessMemoryInfo(proces: RawHandle, dokad: *mut Liczniki, rozmiar: u32) -> i32;
}

/// `PROCESS_MEMORY_COUNTERS`. Przedostatnia liczba to pamięć, którą proces ma tylko dla siebie.
#[repr(C)]
#[derive(Default)]
struct Liczniki {
    rozmiar: u32,
    bledy: u32,
    pamiec: [usize; 8],
}

impl Program {
    fn uchwyt(&self) -> Result<RawHandle> {
        self.proces.raw_handle().context("program już nie działa")
    }

    fn uspij(&self, spi: bool) -> Result<()> {
        let h = self.uchwyt()?;
        // SAFETY: uchwyt jest nasz i ważny, dopóki trzymamy `Child`
        let kod = unsafe { if spi { NtSuspendProcess(h) } else { NtResumeProcess(h) } };
        ensure!(kod >= 0, "Windows nie zmienił stanu programu: {kod:#x}");
        Ok(())
    }

    fn pamiec_mb(&self) -> Result<usize> {
        let mut l = Liczniki { rozmiar: size_of::<Liczniki>() as u32, ..Default::default() };
        // SAFETY: rozmiar zgadza się ze strukturą, a uchwyt jest nasz
        ensure!(unsafe { K32GetProcessMemoryInfo(self.uchwyt()?, &mut l, l.rozmiar) } != 0, "nie znam pamięci programu");
        Ok(l.pamiec[6] >> 20)
    }
}

pub async fn badaj(minut: u64, ziarno: u64) -> Result<()> {
    println!("minut: {minut}, ziarno: {ziarno}");
    w_swiecie(async |swiat| proba(swiat, minut, ziarno).await).await
}

async fn proba(swiat: &Swiat, minut: u64, ziarno: u64) -> Result<()> {
    let strony = para(swiat).await?;
    let licznik = Arc::new(Licznik::default());
    let programy = [strony[0].uruchom(None)?, strony[1].uruchom(None)?];
    let mut pytajacy = [Some(strony[0].rozmowca(1, &strony[1], &licznik)), Some(strony[1].rozmowca(1, &strony[0], &licznik))];
    let mut los = StdRng::seed_from_u64(ziarno);
    zapytaj(&mut pytajacy[0], &mut los).await?; // czeka na start programów

    let start = Instant::now();
    let koniec = start + Duration::from_secs(60 * minut);
    let mut drzemka = start + Duration::from_secs(los.random_range(SEN_CO_S));
    let (mut czasy, mut pytan, mut snow, mut najdluzej_po) = (vec![], 1, 0, Duration::ZERO);
    let na_poczatku = [programy[0].pamiec_mb()?, programy[1].pamiec_mb()?];
    let mut raport = start + Duration::from_secs(600);
    while Instant::now() < koniec {
        sleep(Duration::from_secs(los.random_range(PYTANIE_CO_S))).await;
        let kto = los.random_range(0..2);
        pytan += 1;
        if Instant::now() < drzemka {
            czasy.push(zapytaj(&mut pytajacy[kto], &mut los).await?);
        } else {
            let sen = Duration::from_secs(los.random_range(SEN_TRWA_S));
            let spioch = &programy[1 - kto];
            spioch.uspij(true)?;
            let spi_od = Instant::now();
            let budzik = async {
                sleep(sen).await;
                spioch.uspij(false)
            };
            let (obudzony, trwalo) = tokio::join!(budzik, zapytaj(&mut pytajacy[kto], &mut los));
            obudzony?;
            let (trwalo, spal) = (trwalo?, spi_od.elapsed());
            let po = trwalo.saturating_sub(sen);
            ensure!(trwalo + Duration::from_secs(1) >= sen, "odpowiedział przez sen: {trwalo:?} z {spal:?}");
            ensure!(po <= PO_OBUDZENIU, "po {sen:?} snu odpowiedź przyszła dopiero po {po:.1?}");
            println!("{:>4} min: {} spał {sen:?}, odpowiedź {po:.1?} po obudzeniu", start.elapsed().as_secs() / 60, strony[1 - kto].litera);
            (snow, najdluzej_po) = (snow + 1, najdluzej_po.max(po));
            drzemka = Instant::now() + Duration::from_secs(los.random_range(SEN_CO_S));
        }
        if Instant::now() >= raport {
            raport += Duration::from_secs(600);
            let mut c = std::mem::take(&mut czasy);
            c.sort();
            let (srodek, ostatni) = (c.get(c.len() / 2).copied().unwrap_or_default(), c.last().copied().unwrap_or_default());
            let [a, b] = [programy[0].pamiec_mb()?, programy[1].pamiec_mb()?];
            println!("{:>4} min: pytań {pytan}, mediana {srodek:.1?}, najdłużej {ostatni:.1?}, pamięć {a} i {b} MB", start.elapsed().as_secs() / 60);
        }
    }

    let na_koncu = [programy[0].pamiec_mb()?, programy[1].pamiec_mb()?];
    let [a, b] = programy;
    zamknij(a).await?;
    zamknij(b).await?;
    let mut razem = 0;
    for (moja, druga) in [(&strony[0], &strony[1]), (&strony[1], &strony[0])] {
        razem += porownaj(moja, druga)?;
        let t = std::fs::read_to_string(moja.dziennik())?;
        ensure!(!t.contains("panicked"), "program {} się wysypał, dziennik: {}", moja.litera, moja.dziennik().display());
        let zerwane = t.lines().filter(|l| l.starts_with("Some(") && !l.starts_with("Some(Polaczono)")).count();
        println!("{}: połączenie znikło {zerwane} razy, licząc chwilę przed pierwszym", moja.litera);
    }
    ensure!(razem == pytan, "zadano {pytan} pytań, a w bazach jest {razem}");
    ensure!(na_koncu.iter().zip(na_poczatku).all(|(k, p)| *k <= p + WZROST_MB), "pamięć urosła z {na_poczatku:?} do {na_koncu:?} MB");
    println!(
        "DOBRZE: {minut} min, pytań {pytan}, wszystkie z odpowiedzią. Snów {snow}, po obudzeniu najdłużej {najdluzej_po:.1?}. Pamięć {na_poczatku:?} i na końcu {na_koncu:?} MB"
    );
    Ok(())
}

async fn zapytaj(kto: &mut Option<Rozmowca>, los: &mut StdRng) -> Result<Duration> {
    let mut r = kto.take().context("poprzednie pytanie jeszcze trwa")?;
    let mut jego = StdRng::seed_from_u64(los.random());
    let (r, trwalo) = spawn_blocking(move || {
        let t = tresc(&mut jego);
        let start = Instant::now();
        r.zapytaj(&mut jego, &t);
        (r, start.elapsed())
    })
    .await?;
    *kto = Some(r);
    Ok(trwalo)
}
