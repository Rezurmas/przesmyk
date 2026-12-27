//! Wszystkie czasy w jednym miejscu, żeby próby mogły je skrócić.

use std::time::Duration;

#[derive(Clone, Debug)]
pub struct Czasy {
    /// Co ile opiekun osoby sprawdza drogi, ciszę i dzwonienie.
    pub takt: Duration,
    /// Co ile zamykane są zbędne połączenia i powtarzane jest ogłoszenie głównego.
    pub pora: Duration,
    pub powitanie: Duration,
    pub dzwonienie: Duration,
    /// Po tylu sekundach bez żadnego pakietu pytamy, czy ktoś tam jest, a po `cisza_koniec` uznajemy, że nie.
    pub cisza_puls: Duration,
    pub cisza_koniec: Duration,
    /// Ile ma na odpowiedź stare połączenie po obudzeniu komputera.
    pub cisza_po_obudzeniu: Duration,
    /// Ile czasu ma nowe połączenie obok starego na znalezienie drogi wprost.
    pub proba_wprost: Duration,
    pub poza_od: Duration,
    pub poza_do: Duration,
    /// Od kiedy i co ile szukamy drogi wprost, gdy połączenie idzie przez przekaźnik.
    pub szukanie: [(Duration, Duration); 3],
    pub zapas_po: Duration,
    pub zapas_dodatek: Duration,
    pub list_granica: Duration,
    /// Każdy list zostawia u nas wiersz na zawsze, więc od jednej osoby po tylu od ręki następne wchodzą co `list_co`.
    pub listow_od_reki: u32,
    pub list_co: Duration,
    /// Najczęściej co tyle silnik słyszy o nowym adresie, przeszkodzie albo zmianie drogi jednej osoby.
    pub zmiany_co: Duration,
    pub opoznienie_co: Duration,
    /// Krótka przerwa w dostępie do przekaźnika to jeszcze nie brak internetu. Jego powrót też budzi dzwonienie.
    pub bez_internetu: Duration,
    pub przekazniki_co: Duration,
    pub przekaznik_granica: Duration,
    /// Najczęściej co tyle zmieniamy przekaźnik, przy którym czekamy, bo znajomy umie nas o to prosić bez końca.
    pub dom_co: Duration,
    /// Najczęściej co tyle zamykamy działający tor, żeby zadzwonić bliższym przekaźnikiem.
    pub przenosiny_co: Duration,
    pub zapora_co: Duration,
    pub wyjscie_co: Duration,
}

impl Default for Czasy {
    fn default() -> Self {
        let s = Duration::from_secs;
        let ms = Duration::from_millis;
        Self {
            takt: ms(500),
            pora: s(1),
            powitanie: s(10),
            dzwonienie: s(12),
            cisza_puls: s(3),
            cisza_koniec: s(6),
            cisza_po_obudzeniu: ms(2500),
            proba_wprost: ms(2500),
            poza_od: s(3),
            poza_do: s(60),
            szukanie: [(s(0), s(3)), (s(30), s(10)), (s(300), s(60))],
            zapas_po: ms(150),
            zapas_dodatek: ms(50),
            list_granica: s(10),
            listow_od_reki: 20_000,
            list_co: ms(500),
            zmiany_co: s(3),
            opoznienie_co: s(3),
            bez_internetu: s(5),
            przekazniki_co: s(300),
            przekaznik_granica: s(5),
            dom_co: s(10),
            przenosiny_co: s(600),
            zapora_co: s(600),
            wyjscie_co: s(5),
        }
    }
}
