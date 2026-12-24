//! Prośba do routera o otwarcie portu (UPnP, NAT-PMP, PCP). Tylko po kliknięciu człowieka.

use std::{
    net::{Ipv4Addr, SocketAddr},
    num::NonZeroU16,
    sync::{Mutex, MutexGuard},
    time::Duration,
};

use iroh::Endpoint;
use portmapper::{Client, Config, Protocol};
use tokio::time::timeout;

const CZEKAJ: Duration = Duration::from_secs(12);

pub struct Router {
    petla: bool,
    /// Klient odnawia otwarcie w tle, więc żyje tak długo jak program.
    klient: Mutex<Option<Client>>,
}

impl Router {
    pub fn nowy(petla: bool) -> Self {
        Self { petla, klient: Mutex::new(None) }
    }

    fn klient(&self) -> MutexGuard<'_, Option<Client>> {
        self.klient.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn potwierdzony(&self) -> Option<SocketAddr> {
        let adres = *self.klient().as_ref()?.watch_external_address().borrow();
        adres.filter(|a| publiczny(*a.ip())).map(SocketAddr::V4)
    }

    pub fn otwarty(&self) -> bool {
        self.potwierdzony().is_some()
    }

    /// Prawda tylko wtedy, gdy router potwierdził i podał adres, pod którym naprawdę widać nas z internetu.
    pub async fn otworz(&self, port: u16, dom: &Endpoint) -> bool {
        let Some(port) = NonZeroU16::new(port).filter(|_| !self.petla) else { return false };
        let mut adres = {
            let mut k = self.klient();
            let k = k.get_or_insert_with(|| {
                Client::new(Config { enable_upnp: true, enable_pcp: true, enable_nat_pmp: true, protocol: Protocol::Udp })
            });
            k.update_local_port(port);
            k.procure_mapping();
            k.watch_external_address()
        };
        let _ = timeout(CZEKAJ, adres.wait_for(|a| a.is_some_and(|a| publiczny(*a.ip())))).await;
        match self.potwierdzony() {
            Some(a) => {
                dom.add_external_addr(a).await;
                true
            }
            None => false,
        }
    }
}

/// Router za innym routerem też potwierdzi, ale adres z sieci prywatnej albo operatora nic nie daje.
fn publiczny(ip: Ipv4Addr) -> bool {
    let [a, b, ..] = ip.octets();
    let operatora = a == 100 && (64..128).contains(&b);
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_unspecified()
        || ip.is_broadcast()
        || ip.is_multicast()
        || operatora)
}

#[cfg(test)]
mod proby {
    use super::*;

    #[test]
    fn tylko_adres_widoczny_z_internetu_jest_potwierdzeniem() {
        for zly in [[192, 168, 1, 2], [10, 0, 0, 1], [172, 20, 0, 1], [100, 64, 3, 4], [100, 127, 0, 1], [0, 0, 0, 0], [169, 254, 1, 1]] {
            assert!(!publiczny(zly.into()), "{zly:?}");
        }
        for dobry in [[100, 63, 0, 1], [100, 128, 0, 1], [8, 8, 8, 8]] {
            assert!(publiczny(dobry.into()), "{dobry:?}");
        }
    }
}
