//! Uruchamia dwa programy, zabija je, uruchamia od nowa, a na końcu porównuje ich bazy.

use std::{
    collections::HashMap,
    fs::OpenOptions,
    path::PathBuf,
    process::Stdio,
    sync::{Arc, atomic::Ordering::SeqCst},
    time::{Duration, Instant},
};

use anyhow::{Result, ensure};
use baza::{Baza, Pytanie, StanPytania, WynikPytania};
use proby::{Swiat, api::Api};
use rand::{Rng, SeedableRng, rngs::StdRng};
use silnik::{Czasy, KOD_SMIERCI};
use tokio::{
    process::{Child, ChildStdin, Command},
    sync::watch,
    task::JoinSet,
    time::{sleep, timeout},
};
use wspolne::okno::Kierunek;

use crate::{
    komputer::profil,
    rozmowa::{Licznik, Rozmowca, odpowiedz_na, tresc},
};

/// Rozmów pytających naraz po każdej stronie.
const ROZMOW: u64 = 20;
/// Pytania zadane po kolei, zanim zacznie się zabijanie. Mierzą własną pracę programu.
const SPOKOJNYCH: usize = 100;
const NAJDLUZEJ_NA_LIST: Duration = Duration::from_millis(20);
const MIEJSCA: [&str; 3] = ["przed", "po", "potwierdzenie"];

/// Program działa, dopóki trzymamy jego wejście. Osobno, bo samo czekanie na proces też by je zamknęło.
pub struct Program {
    pub proces: Child,
    wejscie: Option<ChildStdin>,
}

pub struct Strona {
    pub litera: char,
    folder: PathBuf,
    rura: String,
    przekaznik: String,
    smierci: Arc<std::sync::atomic::AtomicU64>,
}

/// Ile razy program zginął: w losowej chwili i w każdym z miejsc.
#[derive(Default, Debug, Clone, Copy)]
struct Smierci {
    losowe: u64,
    w_miejscu: [u64; 3],
}

impl Strona {
    pub fn uruchom(&self, miejsce: Option<String>) -> Result<Program> {
        let dziennik = OpenOptions::new().create(true).append(true).open(self.dziennik())?;
        let mut c = Command::new(std::env::current_exe()?);
        c.arg("komputer").arg(&self.folder).arg(&self.przekaznik);
        c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(dziennik).kill_on_drop(true);
        if let Some(m) = miejsce {
            c.env("PRZESMYK_PADNIJ", m);
        }
        let mut proces = c.spawn()?;
        Ok(Program { wejscie: proces.stdin.take(), proces })
    }

    pub fn dziennik(&self) -> PathBuf {
        self.folder.join("proba.txt")
    }

    /// Zabija i uruchamia program, dopóki nie nadejdzie spokój. Oddaje ostatni, działający proces.
    async fn meczenie(&self, mut spokoj: watch::Receiver<bool>, mut los: StdRng) -> Result<(Program, Smierci)> {
        let mut s = Smierci::default();
        loop {
            let miejsce = los.random_range(0..5usize).checked_sub(2);
            // Potwierdzeń jest kilka razy mniej niż zapisów
            let ktore = los.random_range(1..if miejsce == Some(2) { 60 } else { 250 });
            let mut p = self.uruchom(miejsce.map(|m| format!("{}:{ktore}", MIEJSCA[m])))?;
            let zycie = Duration::from_millis(if miejsce.is_none() { los.random_range(20..1_500) } else { 3_000 });
            let koniec = tokio::select! {
                k = p.proces.wait() => Some(k?),
                _ = sleep(zycie) => None,
                _ = spokoj.wait_for(|s| *s) => None,
            };
            match (koniec, miejsce) {
                (Some(k), Some(m)) if k.code() == Some(KOD_SMIERCI as i32) => s.w_miejscu[m] += 1,
                (Some(k), _) => anyhow::bail!("program {} sam się wyłączył: {k}, dziennik: {}", self.litera, self.dziennik().display()),
                (None, _) => {
                    p.proces.kill().await?;
                    s.losowe += 1;
                }
            }
            self.smierci.fetch_add(1, SeqCst);
            if *spokoj.borrow() {
                return Ok((self.uruchom(None)?, s));
            }
            // Czasem na tyle długo, że druga strona zauważa brak
            sleep(Duration::from_millis(if los.random_bool(0.1) { 1_500 } else { los.random_range(0..150) })).await;
        }
    }

    fn baza(&self) -> Result<Baza> {
        Baza::otworz(&profil(&self.folder)?.plik_bazy())
    }

    pub fn rozmowca(&self, numer: u64, druga: &Strona, licznik: &Arc<Licznik>) -> Rozmowca {
        let sesja = format!("{}{numer:02}", self.litera);
        Rozmowca::nowy(sesja, self.rura.clone(), druga.litera.to_string(), self.smierci.clone(), licznik.clone())
    }
}

/// Grzeczny koniec: program widzi zamknięte wejście i sam się wyłącza.
pub async fn zamknij(mut p: Program) -> Result<()> {
    drop(p.wejscie.take());
    let k = timeout(Duration::from_secs(15), p.proces.wait()).await??;
    ensure!(k.success(), "program nie zamknął się grzecznie: {k}");
    Ok(())
}

pub async fn pilnuj(listow: u64, ziarno: u64) -> Result<()> {
    println!("listów: {listow}, ziarno: {ziarno}");
    w_swiecie(async |swiat| proba(swiat, listow, ziarno).await).await
}

/// Gdy próba się nie uda, folder świata zostaje na dysku, bo tylko bazy i dzienniki mówią dlaczego.
pub async fn w_swiecie(proba: impl AsyncFnOnce(&Swiat) -> Result<()>) -> Result<()> {
    let swiat = Swiat::nowy().await;
    let Err(e) = proba(&swiat).await else { return Ok(()) };
    println!("ŹLE: {e:#}\nbazy i dzienniki zostają w {}", swiat.folder.display());
    std::process::exit(1)
}

/// Dwa komputery, które już się znają. Oba są wyłączone.
pub async fn para(swiat: &Swiat) -> Result<[Arc<Strona>; 2]> {
    let nikt = || Api::nowe(|_| unreachable!("w tej próbie nie ma Claude'a"));
    let (a, b) = (swiat.komputer("a", nikt().await, Czasy::default()).await, swiat.komputer("b", nikt().await, Czasy::default()).await);
    swiat.poznaj(&a, &b, None).await;
    a.c.zamknij().await;
    b.c.zamknij().await;

    let strona = |litera: char| -> Result<Arc<Strona>> {
        let folder = swiat.folder.join(litera.to_string());
        let rura = profil(&folder)?.rura;
        Ok(Arc::new(Strona { litera, folder, rura, przekaznik: swiat.adres_przekaznika.clone(), smierci: Default::default() }))
    };
    Ok([strona('a')?, strona('b')?])
}

async fn proba(swiat: &Swiat, listow: u64, ziarno: u64) -> Result<()> {
    let strony = para(swiat).await?;
    let licznik = Arc::new(Licznik::default());

    let programy = [strony[0].uruchom(None)?, strony[1].uruchom(None)?];
    let mut r = strony[0].rozmowca(99, &strony[1], &licznik);
    let mut czasy = tokio::task::spawn_blocking(move || {
        let mut los = StdRng::seed_from_u64(ziarno);
        (0..=SPOKOJNYCH)
            .map(|_| {
                let t = Instant::now();
                r.zapytaj(&mut los, "Która godzina u Ciebie?");
                t.elapsed()
            })
            .skip(1) // pierwsze czeka na start programów
            .collect::<Vec<_>>()
    })
    .await?;
    czasy.sort();
    let (mediana, p95) = (czasy[SPOKOJNYCH / 2], czasy[SPOKOJNYCH * 95 / 100]);
    println!("pytanie razem z odpowiedzią: mediana {mediana:.1?}, 95 na 100 poniżej {p95:.1?}");
    ensure!(mediana <= 2 * NAJDLUZEJ_NA_LIST, "jeden list kosztuje więcej niż {NAJDLUZEJ_NA_LIST:?}");
    for p in programy {
        zamknij(p).await?;
    }

    let start = Instant::now();
    let (tx, spokoj) = watch::channel(false);
    let mut meczenie = JoinSet::new();
    for (i, s) in strony.iter().enumerate() {
        let (s, spokoj, los) = (s.clone(), spokoj.clone(), StdRng::seed_from_u64(ziarno + 1 + i as u64));
        meczenie.spawn(async move { s.meczenie(spokoj, los).await });
    }
    let mut rozmowy = JoinSet::new();
    let pary = [(&strony[0], &strony[1]), (&strony[1], &strony[0])];
    for (i, (moja, druga)) in pary.into_iter().enumerate() {
        for numer in 0..ROZMOW {
            let mut r = moja.rozmowca(numer, druga, &licznik);
            // Pytanie i odpowiedź to dwa listy, a pytają obie strony
            let ile = listow / 4 / ROZMOW + u64::from(numer < listow / 4 % ROZMOW);
            let mut los = StdRng::seed_from_u64(ziarno + 100 * (i as u64 + 1) + numer);
            rozmowy.spawn_blocking(move || {
                for _ in 0..ile {
                    let t = tresc(&mut los);
                    r.zapytaj(&mut los, &t);
                }
                r
            });
        }
    }
    let mut otwarte = vec![];
    loop {
        tokio::select! {
            w = rozmowy.join_next() => match w {
                Some(r) => otwarte.push(r?),
                None => break,
            },
            // Przed spokojem kończy się tylko błędem
            Some(m) = meczenie.join_next() => {
                m??;
            }
        }
    }
    tx.send(true)?;
    let mut smierci = vec![];
    let mut programy = vec![];
    while let Some(m) = meczenie.join_next().await {
        let (p, s) = m??;
        programy.push(p);
        smierci.push(s);
    }
    let trwalo = start.elapsed();

    tokio::task::spawn_blocking(move || otwarte.iter_mut().for_each(Rozmowca::doczytaj)).await?;
    // Zostały już tylko listy porządkowe
    for s in &strony {
        let do_kiedy = Instant::now() + Duration::from_secs(30);
        while s.baza()?.widok().wychodzace(1)?.len() + s.baza()?.widok().sprawy()?.len() > 0 {
            ensure!(Instant::now() < do_kiedy, "u {} dalej coś czeka: {:#?}", s.litera, s.baza()?.widok().sprawy()?);
            sleep(Duration::from_millis(100)).await;
        }
    }
    for p in programy {
        zamknij(p).await?;
    }
    for s in &strony {
        let t = std::fs::read_to_string(s.dziennik())?;
        ensure!(!t.contains("panicked"), "program {} się wysypał, dziennik: {}", s.litera, s.dziennik().display());
    }

    let mut razem = 0;
    for (moja, druga) in pary {
        razem += porownaj(moja, druga)?;
    }
    let spokojnych = SPOKOJNYCH as u64 + 1;
    ensure!(razem == listow / 4 * 2 + spokojnych, "zadano {} pytań, a w bazach jest {razem}", listow / 4 * 2 + spokojnych);
    let l = |x: &std::sync::atomic::AtomicU64| x.load(SeqCst);
    let ile = |f: fn(&Smierci) -> u64| smierci.iter().map(f).sum::<u64>();
    println!(
        "programy zginęły {} razy: {} w losowej chwili, {} tuż przed zapisem, {} tuż po zapisie, {} tuż po potwierdzeniu",
        ile(|s| s.losowe + s.w_miejscu.iter().sum::<u64>()),
        ile(|s| s.losowe),
        ile(|s| s.w_miejscu[0]),
        ile(|s| s.w_miejscu[1]),
        ile(|s| s.w_miejscu[2]),
    );
    println!("pytań zadanych jeszcze raz: {}, odpowiedzi pokazanych drugi raz: {}", l(&licznik.jeszcze_raz), l(&licznik.drugi_raz));
    println!("DOBRZE: {} listów w {:.0} s, wszystkie doszły raz i do właściwej rozmowy", 2 * razem, trwalo.as_secs_f64());
    Ok(())
}

fn pytania(s: &Strona, k: Kierunek) -> Result<Vec<Pytanie>> {
    s.baza()?.widok().pytania_w_stanie(k, StanPytania::WSZYSTKIE)
}

/// Wszystkie pytania jednej strony, u niej i u drugiej osoby.
pub fn porownaj(moja: &Strona, druga: &Strona) -> Result<u64> {
    let zadane = pytania(moja, Kierunek::Do)?;
    let dostane = pytania(druga, Kierunek::Od)?;
    let mut teksty = HashMap::new();
    for p in &zadane {
        let podpis = p.tekst.lines().next().unwrap_or_default().to_owned();
        ensure!(p.sesja.as_deref() == podpis.split(' ').next(), "pytanie „{podpis}” jest w rozmowie {:?}", p.sesja);
        ensure!(
            p.stan == StanPytania::Koniec && p.wynik == Some(WynikPytania::Odpowiedz),
            "pytanie „{podpis}”: {:?} {:?}",
            p.stan,
            p.wynik
        );
        ensure!(p.odpowiedz.as_ref() == Some(&odpowiedz_na(&p.tekst)), "pytanie „{podpis}” ma cudzą odpowiedź");
        ensure!(teksty.insert(podpis.clone(), p.nr).is_none(), "pytanie „{podpis}” wyszło dwa razy");
    }
    ensure!(zadane.len() == dostane.len(), "strona {} zadała {} pytań, a druga ma {}", moja.litera, zadane.len(), dostane.len());
    let po_numerach: HashMap<_, _> = dostane.iter().map(|p| (p.nr, p)).collect();
    for p in &zadane {
        let d = po_numerach.get(&p.nr);
        let zgodne = d.is_some_and(|d| d.tekst == p.tekst && d.stan == StanPytania::Koniec && d.odpowiedz == p.odpowiedz);
        ensure!(zgodne, "pytanie {} wygląda u drugiej osoby inaczej", p.nr.krotko());
    }
    Ok(zadane.len() as u64)
}
