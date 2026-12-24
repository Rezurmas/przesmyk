//! Serwery, na których leżą wizytówki. Kto zna kod, ten może tam pisać, więc niczemu stamtąd nie ufamy.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use anyhow::{Context, bail};
use async_trait::async_trait;
use data_encoding::BASE64URL_NOPAD;
use iroh::{PublicKey, SecretKey};
use iroh_dns::pkarr::SignedPacket;
use iroh_relay::tls::{CaTlsConfig, default_provider};
use tokio::{
    task::JoinSet,
    time::{Instant, sleep_until},
};

/// Miejsca, pod którymi leżą wizytówki.
#[async_trait]
pub trait Katalog: Send + Sync + 'static {
    async fn opublikuj(&self, miejsce: [u8; 32], wizytowka: Vec<u8>) -> anyhow::Result<()>;
    /// To, co oddał każdy z serwerów, bez sprawdzania.
    async fn znajdz(&self, miejsce: [u8; 32]) -> Vec<Vec<u8>>;
}

type Miejsca = HashMap<[u8; 32], Vec<Vec<u8>>>;

/// Katalog w pamięci, do prób bez internetu.
#[derive(Default, Clone)]
pub struct KatalogPamiec(pub Arc<Mutex<Miejsca>>);

#[async_trait]
impl Katalog for KatalogPamiec {
    async fn opublikuj(&self, miejsce: [u8; 32], wizytowka: Vec<u8>) -> anyhow::Result<()> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).insert(miejsce, vec![wizytowka]);
        Ok(())
    }
    async fn znajdz(&self, miejsce: [u8; 32]) -> Vec<Vec<u8>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).get(&miejsce).cloned().unwrap_or_default()
    }
}

const SERWERY: &[&str] = &["https://dns.iroh.link/pkarr", "https://relay.pkarr.org", "https://pkarr.pubky.app"];
/// Nic nie mówi nikomu, kto przegląda takie serwery.
const REKORD: &str = "_k";
const WAZNY_S: u32 = 300;
const NA_SERWER: Duration = Duration::from_secs(8);
/// Gdy jeden serwer już odpowiedział, na resztę czekamy tylko tyle.
const DOGRYWKA: Duration = Duration::from_millis(1500);

/// Publiczne przekaźniki pkarr po HTTPS, bez sieci DHT, bo ta zdradza adres IP.
pub struct KatalogPkarr {
    siec: reqwest::Client,
    serwery: Vec<String>,
}

impl KatalogPkarr {
    pub fn publiczne() -> anyhow::Result<Self> {
        Self::z_serwerami(SERWERY.iter().map(|s| (*s).to_owned()).collect())
    }

    pub(crate) fn z_serwerami(serwery: Vec<String>) -> anyhow::Result<Self> {
        // Ta sama biblioteka i te same certyfikaty, których używa iroh
        let tls = CaTlsConfig::default().client_config(default_provider()).context("ustawienia szyfrowania")?;
        let siec = reqwest::Client::builder()
            .tls_backend_preconfigured(tls)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(NA_SERWER)
            .build()?;
        Ok(Self { siec, serwery })
    }
}

fn spakuj(miejsce: &[u8; 32], wizytowka: &[u8]) -> anyhow::Result<(PublicKey, Vec<u8>)> {
    let klucz = SecretKey::from_bytes(miejsce);
    let p = SignedPacket::from_txt_strings(&klucz, REKORD, [BASE64URL_NOPAD.encode(wizytowka)], WAZNY_S)
        .map_err(|e| anyhow::anyhow!("wizytówka się nie mieści: {e}"))?;
    Ok((klucz.public(), p.to_relay_payload()))
}

fn rozpakuj(klucz: &PublicKey, b: &[u8]) -> Option<Vec<u8>> {
    let p = SignedPacket::from_relay_payload(klucz, b).ok()?;
    BASE64URL_NOPAD.decode(p.txt_records(REKORD).first()?.as_bytes()).ok()
}

async fn pobierz(siec: reqwest::Client, adres: String, klucz: PublicKey) -> Option<Vec<u8>> {
    let mut o = siec.get(adres).send().await.ok()?.error_for_status().ok()?;
    let mut b = vec![];
    while let Some(c) = o.chunk().await.ok()? {
        b.extend_from_slice(&c);
        if b.len() > SignedPacket::MAX_BYTES {
            return None;
        }
    }
    rozpakuj(&klucz, &b)
}

#[async_trait]
impl Katalog for KatalogPkarr {
    async fn opublikuj(&self, miejsce: [u8; 32], wizytowka: Vec<u8>) -> anyhow::Result<()> {
        let (klucz, b) = spakuj(&miejsce, &wizytowka)?;
        let mut proby = JoinSet::new();
        for s in &self.serwery {
            let q = self.siec.put(format!("{s}/{}", klucz.to_z32())).body(b.clone());
            proby.spawn(async move { q.send().await.is_ok_and(|o| o.status().is_success()) });
        }
        let ile = proby.join_all().await.into_iter().filter(|ok| *ok).count();
        if ile == 0 {
            bail!("żaden serwer nie przyjął wizytówki");
        }
        tracing::debug!(ile, "wizytówka wystawiona");
        Ok(())
    }

    async fn znajdz(&self, miejsce: [u8; 32]) -> Vec<Vec<u8>> {
        let klucz = SecretKey::from_bytes(&miejsce).public();
        let mut proby = JoinSet::new();
        for s in &self.serwery {
            proby.spawn(pobierz(self.siec.clone(), format!("{s}/{}", klucz.to_z32()), klucz));
        }
        let (mut w, mut koniec) = (vec![], Instant::now() + NA_SERWER);
        loop {
            tokio::select! {
                o = proby.join_next() => match o {
                    None => return w,
                    Some(Ok(Some(b))) => {
                        w.push(b);
                        koniec = koniec.min(Instant::now() + DOGRYWKA);
                    }
                    Some(_) => {}
                },
                _ = sleep_until(koniec) => return w,
            }
        }
    }
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn wizytowka_miesci_sie_w_pakiecie() {
        let miejsce = [7; 32];
        let (k, b) = spakuj(&miejsce, &[9; crate::wizytowka::DLUGOSC]).unwrap();
        assert!(b.len() <= SignedPacket::MAX_BYTES, "{}", b.len());
        assert_eq!(rozpakuj(&k, &b), Some(vec![9; crate::wizytowka::DLUGOSC]));
        assert_eq!(rozpakuj(&SecretKey::from_bytes(&[8; 32]).public(), &b), None, "pakiet spod innego miejsca");
        assert_eq!(rozpakuj(&k, &b[..b.len() - 1]), None);
    }

    /// Prawdziwy internet i losowe miejsce, w którym nikt niczego nie szuka.
    #[tokio::test]
    #[ignore = "łączy się z publicznymi serwerami"]
    async fn publiczne_serwery_przyjmuja_i_oddaja() {
        let miejsce = SecretKey::generate().to_bytes();
        let mut dobre = 0;
        for s in SERWERY {
            let k = KatalogPkarr::z_serwerami(vec![(*s).to_owned()]).unwrap();
            let t = Instant::now();
            let zapis = k.opublikuj(miejsce, vec![5; crate::wizytowka::DLUGOSC]).await.is_ok();
            let (po_zapisie, t) = (t.elapsed(), Instant::now());
            let odczyt = k.znajdz(miejsce).await == vec![vec![5; crate::wizytowka::DLUGOSC]];
            println!("{s}: zapis {zapis} {po_zapisie:?}, odczyt {odczyt} {:?}", t.elapsed());
            dobre += usize::from(zapis && odczyt);
        }
        assert!(dobre >= 2, "działa tylko {dobre}");
    }
}
