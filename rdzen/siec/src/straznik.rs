//! Zadania w tle, wspólne dla wszystkich osób: przekaźnik, internet, sen komputera i zapora.

use std::{
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{Duration, Instant},
};

use iroh::Watcher;
use n0_future::StreamExt;
use wspolne::styki::ZdarzenieSieci;

use crate::{
    przekazniki,
    wezel::{NaszPrzekaznik, Wezel},
    wyjscie, zapora,
};

const PRZERWA: Duration = Duration::from_secs(1);
/// Taka dziura między dwoma tyknięciami znaczy, że komputer spał.
const SEN: Duration = Duration::from_secs(10);
const POMIAR_NAJCZESCIEJ: Duration = Duration::from_secs(10);

impl Wezel {
    pub fn pilnuj(self: &Arc<Self>) {
        let zadania = [
            tokio::spawn(self.clone().przekazniki()),
            tokio::spawn(self.clone().zegar()),
            tokio::spawn(self.clone().adresy()),
            tokio::spawn(self.clone().zapora()),
            tokio::spawn(self.clone().wyjscie()),
        ];
        let koniec = self.koniec.clone();
        self.zadania.spawn(async move {
            koniec.cancelled().await;
            zadania.iter().for_each(|z| z.abort());
        });
    }

    pub fn obudz(self: &Arc<Self>) {
        for o in self.wszyscy() {
            o.obudz();
        }
        self.zmierz.notify_one();
        let w = self.clone();
        self.zadania.spawn(async move {
            tokio::join!(w.punkty.dom.network_change(), w.punkty.drzwi.network_change());
        });
    }

    async fn przekazniki(self: Arc<Self>) {
        let (Ok(dns), tls) = (self.punkty.dom.dns_resolver().cloned(), self.punkty.dom.tls_config().clone()) else { return };
        let (mut zmierzone, mut przeniesione): (Option<Instant>, Option<Instant>) = (None, None);
        loop {
            // Gdy nasz przekaźnik milczy, szukamy innego od razu, a nie za kilka minut. Także wtedy, gdy ktoś jest z nami
            // połączony wprost, bo nowe osoby dochodzą tylko przez przekaźnik.
            let co_ile =
                if self.przekaznik_dziala() { self.czasy.przekazniki_co } else { POMIAR_NAJCZESCIEJ.min(self.czasy.przekazniki_co) };
            if zmierzone.is_none_or(|z| z.elapsed() >= co_ile) {
                // Tylko nasza lista. Pomiar pokazuje nasz adres IP temu, czyj jest przekaźnik.
                let co = self.lista.adresy();
                let czasy = przekazniki::zmierz_wszystkie(co, dns.clone(), tls.clone(), self.czasy.przekaznik_granica).await;
                zmierzone = Some(Instant::now());
                let NaszPrzekaznik { url, czasy: poprzednie } = self.przekaznik();
                self.ustaw_przekaznik(NaszPrzekaznik { url: url.clone(), czasy: czasy.clone() });
                self.wybierz(&mut przeniesione).await;
                let po = self.przekaznik();
                let podobne = poprzednie.len() == czasy.len()
                    && czasy.iter().all(|(u, ms)| poprzednie.get(u).is_some_and(|p| p.abs_diff(*ms) <= (p / 5).max(10)));
                if po.url == url && !podobne {
                    self.powiedz_o_przekazniku();
                }
            } else {
                self.wybierz(&mut przeniesione).await;
            }
            tokio::select! {
                _ = self.przekazniki_od_nowa.notified() => {}
                _ = self.zmierz.notified() => zmierzone = None,
                // Budzimy się częściej, bo w trakcie czekania przekaźnik mógł zamilknąć.
                _ = tokio::time::sleep(co_ile.min(POMIAR_NAJCZESCIEJ)) => {}
            }
        }
    }

    fn czasy_znajomych(&self) -> Vec<std::collections::HashMap<iroh::RelayUrl, u32>> {
        self.wszyscy().iter().map(|o| o.czasy_do_przekaznikow()).collect()
    }

    /// Odłożony wybór nie ginie, bo pętla i tak wraca tu co chwilę.
    async fn wybierz(&self, przeniesione: &mut Option<Instant>) {
        let NaszPrzekaznik { url: stary, czasy } = self.przekaznik();
        if czasy.contains_key(&stary) && przeniesione.is_some_and(|p| p.elapsed() < self.czasy.dom_co) {
            return;
        }
        let nowy = przekazniki::najblizszy(&self.lista, &czasy, &self.czasy_znajomych(), Some(&stary));
        let Some(ustawienia) = nowy.filter(|n| *n != stary).and_then(|n| self.lista.ustawienia(&n)) else { return };
        self.punkty.przenies(&ustawienia, &stary).await;
        self.ustaw_przekaznik(NaszPrzekaznik { url: ustawienia.url.clone(), czasy });
        *przeniesione = Some(Instant::now());
        self.zmiany.przekaznik.fetch_add(1, Relaxed);
        self.powiedz_o_przekazniku();
        if let Some(o) = self.obcy.get() {
            o.oglos_od_nowa();
        }
    }

    /// Czy przekaźnik, przy którym czekamy, odpowiada.
    fn przekaznik_dziala(&self) -> bool {
        self.punkty.dom.home_relay_status().get().iter().any(|s| s.is_connected())
    }

    async fn zegar(self: Arc<Self>) {
        let mut ostatnio = Instant::now();
        let mut brak_od: Option<Instant> = None;
        let mut zgloszone = None;
        let mut pomocnicze_dla = None;
        loop {
            tokio::time::sleep(PRZERWA).await;
            if ostatnio.elapsed() > SEN {
                tracing::info!("komputer się obudził");
                self.obudz();
            }
            ostatnio = Instant::now();

            let przekaznik = self.przekaznik_dziala();
            let jest = przekaznik || self.wszyscy().iter().any(|o| o.polaczona());
            if jest {
                brak_od = None;
            }
            let brak = brak_od.get_or_insert_with(Instant::now).elapsed() >= self.czasy.bez_internetu;
            if jest || brak {
                self.internet.store(jest, Relaxed);
                if zgloszone != Some(jest) {
                    zgloszone = Some(jest);
                    self.zglos(ZdarzenieSieci::Internet { jest });
                    if jest {
                        self.wszyscy().iter().for_each(|o| o.gesto());
                    }
                }
            }
            // Dopiero gdy stoimy przy właściwym przekaźniku. Wcześniej biblioteka nie miałaby domu, którego się trzyma.
            let url = self.przekaznik().url;
            if przekaznik && !self.petla && pomocnicze_dla.as_ref() != Some(&url) {
                self.punkty.pomocnicze(self.lista.pomocnicze(&url)).await;
                pomocnicze_dla = Some(url);
            }
        }
    }

    /// Nasz adres w internecie się zmienił: licznik do opisu, a do osób dzwonimy od nowa gęsto.
    async fn adresy(self: Arc<Self>) {
        let mut raporty = self.punkty.dom.net_report().stream();
        while let Some(r) = raporty.next().await {
            if let Some(r) = r
                && self.zmiany.zapisz(&r)
            {
                self.wszyscy().iter().for_each(|o| o.gesto());
            }
        }
    }

    /// Często, bo to tylko odczyt z pamięci, a podpowiedź ma zniknąć zaraz po wyłączeniu VPN-u.
    async fn wyjscie(self: Arc<Self>) {
        if self.petla {
            return;
        }
        loop {
            let Ok(co) = tokio::task::spawn_blocking(wyjscie::przeszkoda).await else { return };
            self.ustaw_przeszkode(co);
            tokio::time::sleep(self.czasy.wyjscie_co).await;
        }
    }

    async fn zapora(self: Arc<Self>) {
        let mut blokowala = false;
        loop {
            // COM i setki reguł zajmują chwilę, więc osobny wątek.
            let blokuje = tokio::task::spawn_blocking(zapora::blokuje_nas).await;
            match blokuje {
                Ok(Ok(blokuje)) => {
                    if blokuje != blokowala {
                        tracing::info!(blokuje, "zapora Windows");
                        self.zglos(ZdarzenieSieci::Zapora { blokuje });
                    }
                    blokowala = blokuje;
                    self.zmiany.zapora.store(blokuje, Relaxed);
                }
                Ok(Err(e)) => tracing::debug!(kod = e.code().0, "nie da się odczytać reguł zapory"),
                Err(_) => return,
            }
            tokio::time::sleep(self.czasy.zapora_co).await;
        }
    }
}
