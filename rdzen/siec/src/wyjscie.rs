//! Którędy ten komputer wychodzi do internetu. VPN i internet z telefonu zwykle zamykają drogę wprost, a człowiek może je
//! wyłączyć, więc warto mu powiedzieć, że chodzi o nie. Tylko czyta tablice Windows: niczego nie wysyła i nie zmienia.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use windows::{
    Win32::{
        NetworkManagement::{
            IpHelper::{GetBestRoute2, GetIfEntry2, MIB_IF_ROW2, MIB_IPFORWARD_ROW2},
            Rras::{RASCONNW, RasEnumConnectionsW},
        },
        Networking::WinSock::{AF_INET, SOCKADDR_INET},
        System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RegGetValueW},
    },
    core::{GUID, HSTRING, w},
};
use wspolne::styki::Przeszkoda;

/// Jakikolwiek komputer w internecie. Windows sprawdza tylko w swojej tablicy, którą kartą by do niego poszedł.
const GDZIES: [IpAddr; 2] =
    [IpAddr::V4(Ipv4Addr::new(4, 0, 0, 1)), IpAddr::V6(Ipv6Addr::new(0x2a00, 0x1450, 0, 0, 0, 0, 0, 1))];

// Rodzaje kart, pole ifType
const PPP: u32 = 23;
const WIRTUALNA: u32 = 53;
const TUNEL: u32 = 131;
const KOMORKOWE: [u32; 2] = [243, 244];

/// Karty wielu programów VPN udają zwykły kabel i zdradza je tylko opis.
const VPN: [&str; 11] = [
    "vpn", "tap-", "wireguard", "wintun", "anyconnect", "fortinet", "pangp", "check point virtual", "juniper", "pulse secure",
    "sonicwall",
];
/// Telefon podłączony kablem albo przez Bluetooth.
const TELEFON: [&str; 3] = ["remote ndis", "apple mobile device", "bluetooth"];
/// Internet z iPhone'a i ze starszego Androida ma zawsze ten sam adres bramy.
const BRAMA_TELEFONU: [Ipv4Addr; 2] = [Ipv4Addr::new(172, 20, 10, 1), Ipv4Addr::new(192, 168, 43, 1)];
/// Nowszy Android przedstawia się tak, gdy przydziela adres, a Windows zapisuje jego odpowiedź. Opis: [MS-DHCPE] 2.2.2.6.
const ANDROID: &[u8] = b"ANDROID_METERED";

/// Karta sieciowa, przez którą idzie internet.
#[derive(Default)]
struct Karta {
    rodzaj: u32,
    opis: String,
    brama: Option<Ipv4Addr>,
    /// To, co przysłał komputer, który przydzielił nam adres.
    dhcp: Vec<u8>,
    vpn_windows: bool,
}

pub fn przeszkoda() -> Option<Przeszkoda> {
    ocen(&karta()?)
}

fn ocen(k: &Karta) -> Option<Przeszkoda> {
    let opis = k.opis.to_lowercase();
    let jest = |slowa: &[&str]| slowa.iter().any(|s| opis.contains(s));
    if matches!(k.rodzaj, WIRTUALNA | TUNEL) || (k.rodzaj == PPP && k.vpn_windows) || jest(&VPN) {
        return Some(Przeszkoda::Vpn);
    }
    let telefon = KOMORKOWE.contains(&k.rodzaj)
        || jest(&TELEFON)
        || k.brama.is_some_and(|b| BRAMA_TELEFONU.contains(&b))
        || k.dhcp.windows(ANDROID.len()).any(|w| w == ANDROID);
    telefon.then_some(Przeszkoda::Telefon)
}

/// `None`, gdy internetu nie ma wcale.
fn karta() -> Option<Karta> {
    let droga = GDZIES.iter().find_map(|dokad| {
        let (mut droga, mut skad) = (MIB_IPFORWARD_ROW2::default(), SOCKADDR_INET::default());
        let dokad = SOCKADDR_INET::from(SocketAddr::new(*dokad, 0));
        // SAFETY: wszystkie wskaźniki prowadzą do zmiennych, które żyją do końca wywołania.
        unsafe { GetBestRoute2(None, 0, None, &dokad, 0, &mut droga, &mut skad) }.is_ok().then_some(droga)
    })?;
    let mut k = MIB_IF_ROW2 { InterfaceIndex: droga.InterfaceIndex, ..Default::default() };
    // SAFETY: jak wyżej.
    if unsafe { GetIfEntry2(&mut k) }.is_err() {
        return None;
    }
    // SAFETY: rodzina adresu mówi, która część unii jest wypełniona.
    let brama = unsafe { (droga.NextHop.si_family == AF_INET).then(|| Ipv4Addr::from(droga.NextHop.Ipv4.sin_addr)) };
    Some(Karta {
        rodzaj: k.Type,
        opis: tekst(&k.Description),
        brama,
        dhcp: odpowiedz_dhcp(k.InterfaceGuid),
        vpn_windows: k.Type == PPP && vpn_windows(),
    })
}

fn tekst(t: &[u16]) -> String {
    String::from_utf16_lossy(t.split(|z| *z == 0).next().unwrap_or_default())
}

fn odpowiedz_dhcp(karta: GUID) -> Vec<u8> {
    let klucz = HSTRING::from(format!(r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\{{{karta:?}}}"));
    let mut dane = vec![0u8; 16 << 10];
    let mut ile = dane.len() as u32;
    // SAFETY: bufor ma tyle bajtów, ile podajemy, a `ile` mówi potem, ile z nich Windows wypełnił.
    let w = unsafe {
        let bufor = Some(dane.as_mut_ptr().cast());
        RegGetValueW(HKEY_LOCAL_MACHINE, &klucz, w!("DhcpInterfaceOptions"), RRF_RT_REG_BINARY, None, bufor, Some(&mut ile))
    };
    dane.truncate(if w.is_ok() { ile as usize } else { 0 });
    dane
}

/// Karta PPP to albo VPN wbudowany w Windows, albo zwykłe łącze od operatora, z którym komputer łączy się sam.
fn vpn_windows() -> bool {
    let mut polaczenia = [RASCONNW::default(); 8];
    polaczenia[0].dwSize = size_of::<RASCONNW>() as u32;
    let (mut bajty, mut ile) = (size_of_val(&polaczenia) as u32, 0);
    // SAFETY: bufor ma tyle bajtów, ile podajemy, a Windows wypełnia w nim `ile` wpisów.
    let w = unsafe { RasEnumConnectionsW(Some(polaczenia.as_mut_ptr()), &mut bajty, &mut ile) };
    w == 0
        && polaczenia.iter().take(ile as usize).any(|p| {
            let rodzaj = p.szDeviceType;
            tekst(&rodzaj).eq_ignore_ascii_case("vpn")
        })
}

#[cfg(test)]
mod proby {
    use super::*;

    fn k(rodzaj: u32, opis: &str, brama: [u8; 4]) -> Karta {
        Karta { rodzaj, opis: opis.into(), brama: Some(brama.into()), ..Default::default() }
    }

    #[test]
    fn poznaje_vpn_i_telefon_a_domowej_sieci_sie_nie_czepia() {
        use Przeszkoda::{Telefon, Vpn};
        const DOM: [u8; 4] = [192, 168, 1, 1];
        for (karta, co) in [
            (k(53, "WireGuard Tunnel", [0; 4]), Some(Vpn)),
            (k(53, "Cloudflare WARP", [0; 4]), Some(Vpn)),
            (k(6, "TAP-Windows Adapter V9", [10, 8, 0, 1]), Some(Vpn)),
            (k(6, "Cisco AnyConnect Virtual Miniport Adapter for Windows x64", [10, 0, 0, 1]), Some(Vpn)),
            (Karta { vpn_windows: true, ..k(23, "Praca", [0; 4]) }, Some(Vpn)),
            (k(23, "Internet od operatora", [0; 4]), None),
            (k(243, "Generic Mobile Broadband Adapter", [10, 0, 0, 1]), Some(Telefon)),
            (k(6, "Remote NDIS based Internet Sharing Device", [192, 168, 42, 129]), Some(Telefon)),
            (k(71, "Intel(R) Wi-Fi 6E AX211 160MHz", [172, 20, 10, 1]), Some(Telefon)),
            (Karta { dhcp: b"\x2b\0\0\0\x0fANDROID_METERED\0".into(), ..k(71, "Intel(R) Wi-Fi 6E AX211 160MHz", [192, 168, 201, 7]) }, Some(Telefon)),
            (k(71, "Intel(R) Wi-Fi 6E AX211 160MHz", DOM), None),
            (k(6, "Realtek PCIe GbE Family Controller", DOM), None),
            (k(6, "Hyper-V Virtual Ethernet Adapter", DOM), None),
        ] {
            assert_eq!(ocen(&karta), co, "{} {}", karta.rodzaj, karta.opis);
        }
    }

    /// Wynik zależy od tego, jak podłączony jest komputer, więc próba sprawdza tylko sam odczyt.
    #[test]
    fn czyta_prawdziwa_karte() {
        let Some(k) = karta() else { return };
        assert!(k.rodzaj != 0 && !k.opis.is_empty());
    }
}
