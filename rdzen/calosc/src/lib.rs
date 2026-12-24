//! Składa części w jeden działający program, jeszcze bez okien. Tego samego używa aplikacja i próby całości.

use std::{path::PathBuf, sync::Arc};

use anyhow::{Context, Result};
use async_trait::async_trait;
use baza::Baza;
use bytes::Bytes;
use klod::KonfigKlod;
use siec::Przekazniki;
use silnik::{Czasy, Czesci, KonfigSilnika, Silnik, Wyjscia};
use spotkanie::Katalog;
use tokio::{sync::mpsc, task::JoinHandle};
use wspolne::{
    Klucz, Nr,
    kod::Kod,
    profil::Profil,
    protokol::Paczka,
    styki::{BladPlikow, Kanal, Odbiorca, Pliki, Siec, Spisane, Strumien},
    teraz_ms,
    tozsamosc::{Punkt, Tozsamosc},
};

pub struct Ustawienia {
    pub profil: Profil,
    pub wersja: String,
    pub przekazniki: Przekazniki,
    pub katalog: Arc<dyn Katalog>,
    /// Program `przesmyk-mcp.exe`, który uruchamia Claude Code.
    pub mcp: PathBuf,
    /// Program `claude`. Puste: szukamy sami.
    pub claude: Option<PathBuf>,
    /// Dodatkowe zmienne dla Claude'a. Tylko dla prób.
    pub zmienne: Vec<(String, String)>,
    pub czasy: Czasy,
}

pub struct Calosc {
    pub silnik: Silnik,
    pub siec: Arc<dyn Siec>,
    potok: JoinHandle<()>,
}

impl Calosc {
    /// Grzeczne zamknięcie: znajomi od razu widzą, że nas nie ma, a nie po minucie ciszy.
    pub async fn zamknij(self) {
        self.potok.abort();
        self.silnik.zakoncz().await;
        self.siec.zamknij().await;
    }
}

pub async fn uruchom(u: Ustawienia) -> Result<(Calosc, Wyjscia)> {
    let p = &u.profil;
    let plik = p.plik_bazy();
    let tozsamosc = Arc::new(Tozsamosc::wczytaj_albo_utworz(&p.plik_tozsamosci())?);
    let mut baza = Baza::otworz(&plik)?;
    let kod = moj_kod(&mut baza, tozsamosc.klucz()).await?;
    let (port, nowi) = {
        let w = baza.widok();
        (w.ustawienie::<u16>("port")?, w.ustawienie("nowi")?.unwrap_or(true))
    };
    let konfig = KonfigSilnika {
        wersja: u.wersja.clone(),
        klucz: tozsamosc.klucz(),
        drzwi: tozsamosc.punkt(Punkt::Drzwi),
        kod,
        pobrane: p.pobrane.clone(),
        czasy: u.czasy,
        zegar: Arc::new(teraz_ms),
    };
    let (silnik, rozruch) = Silnik::nowy(konfig, baza);
    // Potok przed siecią: gdy program już działa, druga kopia kończy się tutaj i nie rusza cudzych połączeń
    let potok = silnik::potok::uruchom(silnik.clone(), p.rura.clone(), u.wersja).context("Przesmyk już działa")?;
    let pliki: Arc<dyn Pliki> = Arc::new(BezPlikow);
    let (_z_plikow, zdarzenia_plikow) = mpsc::unbounded_channel();
    let k = siec::Konfig {
        tozsamosc,
        kod,
        port,
        przekazniki: u.przekazniki,
        katalog: u.katalog,
        tylko_petla: p.tylko_petla,
        przyjmuj_nowych: nowi,
        ostatni_przekaznik: None,
    };
    let (siec, z_sieci) = siec::uruchom(k, Arc::new(DoSilnika { silnik: silnik.clone(), pliki: pliki.clone() })).await?;
    if port != Some(siec.port()) {
        // Stały port pozwala na regułę w routerze. Zapis osobnym połączeniem, bo bazę ma już silnik.
        let nowy = siec.port();
        let zapis = tokio::task::spawn_blocking(move || Baza::otworz(&plik)?.zapisz(|w| w.ustaw("port", &nowy))).await?;
        if let Err(e) = zapis {
            tracing::warn!(blad = format!("{e:#}"), "nie zapisałem portu");
        }
    }
    let klod = klod::uruchom(KonfigKlod { lustro: p.lustro.clone(), wtyczka: p.folder_wtyczki(), mcp: u.mcp, claude: u.claude, zmienne: u.zmienne });
    let wyjscia = rozruch.start(Czesci { siec: siec.clone(), pliki, klod }, z_sieci, zdarzenia_plikow)?;
    Ok((Calosc { silnik, siec, potok }, wyjscia))
}

/// Liczy się sekundę, więc tylko raz. Zapisany razem z kluczem, bo do innego klucza należy inny kod.
async fn moj_kod(baza: &mut Baza, klucz: Klucz) -> Result<Kod> {
    let zapisany = baza.widok().ustawienie::<(Klucz, String)>("kod")?;
    if let Some((k, kod)) = zapisany
        && k == klucz
        && let Ok(kod) = Kod::czytaj(&kod)
    {
        return Ok(kod);
    }
    let kod = tokio::task::spawn_blocking(move || Kod::z_klucza(&klucz)).await.context("nie policzyłem kodu")?;
    baza.zapisz(|w| w.ustaw("kod", &(klucz, kod.to_string())))?;
    Ok(kod)
}

struct DoSilnika {
    silnik: Silnik,
    pliki: Arc<dyn Pliki>,
}

#[async_trait]
impl Odbiorca for DoSilnika {
    async fn list(&self, od: Klucz, tresc: Bytes) -> Option<Bytes> {
        self.silnik.list(od, tresc).await
    }
    async fn plik(&self, od: Klucz, s: Strumien) {
        self.pliki.strumien(od, s).await;
    }
}

/// Dopóki nie ma skrzyni `pliki`, każda przesyłka mówi wprost, że się nie uda.
struct BezPlikow;

#[async_trait]
impl Pliki for BezPlikow {
    async fn spisz(&self, _: Nr, _: Vec<PathBuf>) -> Result<Spisane, BladPlikow> {
        Err(BladPlikow::Dysk("ta wersja nie przesyła jeszcze plików".into()))
    }
    async fn wyslij(&self, _: Nr, _: Arc<dyn Kanal>) -> Result<(), BladPlikow> {
        Err(BladPlikow::Nieznana)
    }
    async fn przyjmij(&self, _: Klucz, _: Paczka, _: PathBuf) -> Result<(), BladPlikow> {
        Err(BladPlikow::Dysk("ta wersja nie przyjmuje jeszcze plików".into()))
    }
    async fn strumien(&self, _: Klucz, _: Strumien) {}
    async fn porzuc(&self, _: Nr) {}
    async fn posprzataj(&self, _: Vec<Nr>) {}
}
