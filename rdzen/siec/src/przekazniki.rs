//! Lista przekaźników, własny pomiar czasu do nich i wybór tego, przy którym czekamy.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
    time::{Duration, Instant},
};

use anyhow::{Context, ensure};
use iroh::{RelayConfig, RelayMode, RelayUrl, SecretKey, dns::DnsResolver};
use iroh_relay::{
    client::ClientBuilder,
    protos::relay::{ClientToRelayMsg, RelayToClientMsg},
};
use n0_future::{SinkExt, StreamExt};
use tokio::{task::JoinSet, time::timeout};

/// Znajomy może nam podać najwyżej tyle przekaźników spoza naszej listy, żebyśmy je zmierzyli.
const CUDZYCH_NA_OSOBE: usize = 3;
const NAJDLUZSZY_ADRES: usize = 200;
/// Osoba, która nie zna przekaźnika, dolicza do niego tyle milisekund.
const NIEZNANY_MS: u32 = 300;

/// Przekaźniki, z których wolno wybierać. Własny z ustawień stoi na liście na równych prawach.
#[derive(Clone, Debug)]
pub struct Przekazniki(Vec<Arc<RelayConfig>>);

impl Przekazniki {
    pub fn publiczne() -> Self {
        Self(RelayMode::Default.relay_map().relays())
    }

    /// Tylko te. Do prób i dla kogoś, kto nie chce publicznych.
    pub fn tylko(adresy: impl IntoIterator<Item = RelayUrl>) -> Self {
        Self(adresy.into_iter().map(|u| Arc::new(RelayConfig::new(u, None))).collect())
    }

    /// Dokłada własny przekaźnik z ustawień. Błąd to gotowe zdanie dla człowieka.
    pub fn z_wlasnym(mut self, adres: &str) -> anyhow::Result<Self> {
        let url = adres.trim().parse::<RelayUrl>().context("Adres przekaźnika jest nieprawidłowy.")?;
        ensure!(url.scheme() == "https" && url.host_str().is_some(), "Adres przekaźnika musi zaczynać się od https://.");
        if !self.zna(&url) {
            self.0.push(Arc::new(RelayConfig::new(url, None)));
        }
        Ok(self)
    }

    pub fn adresy(&self) -> Vec<RelayUrl> {
        self.0.iter().map(|r| r.url.clone()).collect()
    }

    pub fn zna(&self, url: &RelayUrl) -> bool {
        self.0.iter().any(|r| r.url == *url)
    }

    pub fn ustawienia(&self, url: &RelayUrl) -> Option<Arc<RelayConfig>> {
        self.0.iter().find(|r| r.url == *url).cloned()
    }

    /// Publiczne przekaźniki, które umieją powiedzieć, jaki mamy adres w internecie. Własny z ustawień może tego nie umieć.
    pub fn pomocnicze(&self, oprocz: &RelayUrl) -> Vec<Arc<RelayConfig>> {
        self.0.iter().filter(|r| r.quic.is_some() && r.url != *oprocz).take(2).cloned().collect()
    }
}

/// Adres przekaźnika od znajomego. Trafia do nas z sieci, więc przepuszczamy tylko zwykłe `https` z nazwą domeny.
pub fn od_znajomego(adres: &str, petla: bool) -> Option<RelayUrl> {
    if adres.len() > NAJDLUZSZY_ADRES {
        return None;
    }
    let url = adres.parse::<RelayUrl>().ok()?;
    let zwykly =
        url.scheme() == "https" && url.domain().is_some_and(|d| d.contains('.')) && url.username().is_empty() && url.password().is_none();
    (petla || zwykly).then_some(url)
}

/// Czasy ze strony znajomego: bez śmieci i nie więcej, niż mogłoby mieć sens.
pub fn czasy_od_znajomego(czasy: Vec<(String, u32)>, petla: bool) -> HashMap<RelayUrl, u32> {
    czasy.into_iter().take(32).filter_map(|(u, ms)| Some((od_znajomego(&u, petla)?, ms.min(10_000)))).collect()
}

/// Czas obiegu do przekaźnika zwykłym połączeniem, takim samym, jakim pójdą listy.
pub async fn zmierz(url: RelayUrl, dns: DnsResolver, tls: rustls::ClientConfig, granica: Duration) -> Option<Duration> {
    timeout(granica, async {
        let mut k = ClientBuilder::new(url, SecretKey::generate(), dns).tls_client_config(tls).connect().await.ok()?;
        let mut najkrotszy: Option<Duration> = None;
        for i in 0..3u8 {
            let znak = [i + 1; 8];
            let start = Instant::now();
            k.send(ClientToRelayMsg::Ping(znak)).await.ok()?;
            loop {
                match k.next().await?.ok()? {
                    RelayToClientMsg::Pong(x) if x == znak => break,
                    _ => {}
                }
            }
            let t = start.elapsed();
            najkrotszy = Some(najkrotszy.map_or(t, |n| n.min(t)));
        }
        najkrotszy
    })
    .await
    .ok()?
}

/// Mierzy wszystkie, po cztery naraz. Ten, który milczy, w wyniku nie występuje.
pub async fn zmierz_wszystkie(
    adresy: Vec<RelayUrl>,
    dns: DnsResolver,
    tls: rustls::ClientConfig,
    granica: Duration,
) -> BTreeMap<RelayUrl, u32> {
    let mut czekaja = adresy.into_iter();
    let mut w_toku = JoinSet::new();
    let mut wynik = BTreeMap::new();
    loop {
        while w_toku.len() < 4 {
            let Some(url) = czekaja.next() else { break };
            let (dns, tls) = (dns.clone(), tls.clone());
            w_toku.spawn(async move { (url.clone(), zmierz(url, dns, tls, granica).await) });
        }
        match w_toku.join_next().await {
            Some(Ok((url, Some(t)))) => {
                wynik.insert(url, t.as_millis().try_into().unwrap_or(u32::MAX));
            }
            Some(_) => {}
            None => return wynik,
        }
    }
}

/// Co mierzyć: naszą listę i kilka przekaźników, przy których czekają znajomi, żeby też mogli je z nami porównać.
pub fn do_zmierzenia(nasze: &Przekazniki, znajomych: &[HashMap<RelayUrl, u32>]) -> Vec<RelayUrl> {
    let mut wynik = nasze.adresy();
    for z in znajomych {
        let mut cudze: Vec<_> = z.iter().filter(|(u, _)| !nasze.zna(u)).collect();
        cudze.sort_by_key(|(u, ms)| (**ms, (*u).clone()));
        for (u, _) in cudze.into_iter().take(CUDZYCH_NA_OSOBE) {
            if !wynik.contains(u) {
                wynik.push(u.clone());
            }
        }
    }
    wynik
}

/// Najbliższy nam i znajomym razem. Obecny zostaje, dopóki inny nie jest wyraźnie lepszy.
pub fn najblizszy(
    nasze: &Przekazniki,
    moje: &BTreeMap<RelayUrl, u32>,
    znajomych: &[HashMap<RelayUrl, u32>],
    obecny: Option<&RelayUrl>,
) -> Option<RelayUrl> {
    let mierzyli: Vec<_> = znajomych.iter().filter(|z| !z.is_empty()).collect();
    let koszt = |url: &RelayUrl, ms: u32| {
        let ich: u64 = mierzyli.iter().map(|z| u64::from(*z.get(url).unwrap_or(&NIEZNANY_MS))).sum();
        u64::from(ms) + ich / (mierzyli.len().max(1) as u64)
    };
    let (naj, url) = moje.iter().filter(|(u, _)| nasze.zna(u)).map(|(u, ms)| (koszt(u, *ms), u)).min()?;
    if let Some((o, ms)) = obecny.and_then(|o| Some((o, *moje.get(o)?))) {
        let teraz = koszt(o, ms);
        if nasze.zna(o) && teraz <= naj + (naj / 5).max(20) {
            return Some(o.clone());
        }
    }
    Some(url.clone())
}

#[cfg(test)]
mod proby {
    use super::*;

    fn u(n: u8) -> RelayUrl {
        format!("https://p{n}.example.org").parse().expect("adres")
    }

    fn moje(x: &[(u8, u32)]) -> BTreeMap<RelayUrl, u32> {
        x.iter().map(|(n, ms)| (u(*n), *ms)).collect()
    }

    fn ich(x: &[(u8, u32)]) -> HashMap<RelayUrl, u32> {
        x.iter().map(|(n, ms)| (u(*n), *ms)).collect()
    }

    #[test]
    fn wybiera_najblizszy_obu_osobom() {
        let lista = Przekazniki::tylko([u(1), u(2), u(3)]);
        let (a, b) = ([(1, 10), (2, 40), (3, 90)], [(1, 200), (2, 50), (3, 45)]);
        assert_eq!(najblizszy(&lista, &moje(&a), &[], None), Some(u(1)));
        assert_eq!(najblizszy(&lista, &moje(&a), &[ich(&b)], None), Some(u(2)));
        assert_eq!(najblizszy(&lista, &moje(&b), &[ich(&a)], None), Some(u(2)), "obie strony dochodzą do tego samego");
    }

    #[test]
    fn obecny_zostaje_przy_malej_roznicy_a_milczacy_odpada() {
        let lista = Przekazniki::tylko([u(1), u(2)]);
        assert_eq!(najblizszy(&lista, &moje(&[(1, 30), (2, 45)]), &[], Some(&u(2))), Some(u(2)));
        assert_eq!(najblizszy(&lista, &moje(&[(1, 30), (2, 145)]), &[], Some(&u(2))), Some(u(1)));
        assert_eq!(najblizszy(&lista, &moje(&[(1, 30)]), &[], Some(&u(2))), Some(u(1)));
        assert_eq!(najblizszy(&lista, &moje(&[]), &[], Some(&u(2))), None);
    }

    #[test]
    fn wlasny_przekaznik_na_rownych_prawach() {
        let lista = Przekazniki::tylko([u(1)]).z_wlasnym(" https://p2.example.org ").expect("dobry adres");
        assert_eq!(najblizszy(&lista, &moje(&[(1, 90), (2, 10)]), &[], Some(&u(1))), Some(u(2)));
        assert!(Przekazniki::tylko([]).z_wlasnym("http://p2.example.org").is_err());
        assert!(Przekazniki::tylko([]).z_wlasnym("byle co").is_err());
        assert_eq!(Przekazniki::tylko([u(1)]).z_wlasnym("https://p1.example.org").expect("dobry adres").adresy().len(), 1);
        assert!(!Przekazniki::publiczne().adresy().is_empty());
    }

    #[test]
    fn cudze_adresy_sa_przesiewane() {
        for zly in
            ["http://p1.example.org", "https://127.0.0.1", "https://[::1]:80", "https://localhost", "https://a:b@p1.example.org", "x"]
        {
            assert_eq!(od_znajomego(zly, false), None, "{zly}");
        }
        assert_eq!(od_znajomego(&format!("https://{}.org", "a".repeat(300)), false), None);
        assert_eq!(od_znajomego("https://p1.example.org", false), Some(u(1)));
        let cudze: HashMap<_, _> = (10..30).map(|n| (u(n), 5)).collect();
        assert_eq!(do_zmierzenia(&Przekazniki::tylko([u(1)]), &[cudze]).len(), 1 + CUDZYCH_NA_OSOBE);
    }
}
