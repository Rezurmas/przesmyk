//! Jeden kompletny program bez okien, w osobnym procesie, który w każdej chwili może zostać zabity.

use std::{
    io::Read as _,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::Result;
use calosc::Ustawienia;
use siec::Przekazniki;
use silnik::{Czasy, Wyjscia};
use spotkanie::KatalogPamiec;
use wspolne::{
    okno::{Polecenie, TypSprawy},
    profil::Profil,
};

pub fn profil(folder: &Path) -> Result<Profil> {
    let mut p = Profil::nowy("proba", Some(folder))?;
    p.tylko_petla = true;
    Ok(p)
}

/// Działa, dopóki nadzorca trzyma otwarte wejście. Gdy zginie nadzorca, program też się zamknie.
pub async fn dzialaj(folder: &Path, przekaznik: &str) -> Result<()> {
    let filtr = tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "warn".into());
    tracing_subscriber::fmt().with_env_filter(filtr).with_ansi(false).with_writer(std::io::stderr).init();
    let nie_ma = folder.join("nie-ma.exe");
    let ms = Duration::from_millis;
    let u = Ustawienia {
        profil: profil(folder)?,
        wersja: "0.0.0".into(),
        przekazniki: Przekazniki::tylko([przekaznik.parse()?]),
        katalog: Arc::new(KatalogPamiec::default()),
        // W tej próbie nie ma Claude Code, więc program nie może trafić na prawdziwe
        mcp: nie_ma.clone(),
        claude: Some(nie_ma),
        zmienne: vec![("CLAUDE_CONFIG_DIR".into(), folder.join("claude").to_string_lossy().into_owned())],
        czasy: Czasy { ponawianie: vec![ms(50), ms(100), ms(200), ms(500)], skrzynka_pelna: ms(300), ..Czasy::default() },
    };
    let start = Instant::now();
    let (c, Wyjscia { mut stan, .. }) = calosc::uruchom(u).await?;
    eprintln!("start po {:?}", start.elapsed());
    let silnik = c.silnik.clone();
    let wlasciciel = tokio::spawn(async move {
        let mut lacznosc = None;
        loop {
            let s = stan.borrow_and_update().clone();
            let teraz = s.ludzie.first().map(|c| c.lacznosc);
            if teraz != lacznosc {
                eprintln!("{teraz:?} po {:?}", start.elapsed());
                lacznosc = teraz;
            }
            for x in &s.czeka {
                let p = match x.typ {
                    TypSprawy::Pytanie => Polecenie::Odpisz { sprawa: x.id, tekst: crate::rozmowa::odpowiedz_na(&x.tekst) },
                    TypSprawy::Dosc | TypSprawy::Wyslac => Polecenie::Tak { sprawa: x.id },
                    // Odpowiedź dla zamkniętej rozmowy: ta rozmowa sama po nią wróci
                    _ => continue,
                };
                silnik.polecenie(p).await;
            }
            if stan.changed().await.is_err() {
                return;
            }
        }
    });
    tokio::task::spawn_blocking(|| std::io::stdin().read(&mut [0])).await??;
    wlasciciel.abort();
    c.zamknij().await;
    Ok(())
}
