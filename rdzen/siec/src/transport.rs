//! Ustawienia QUIC, wspólne dla obu punktów.

use std::{sync::Arc, time::Duration};

use iroh::endpoint::{Connection, QuicTransportConfig};
use noq::VarInt;

use crate::predkosc::{Pokretlo, Reguly};

const MIB: u32 = 1 << 20;
/// Droga bez żadnego pakietu przez tyle czasu jest martwa. Puls idzie trzy razy częściej.
const CISZA_DROGI: Duration = Duration::from_secs(5);
const PULS_DROGI: Duration = Duration::from_millis(1500);
const CISZA_POLACZENIA: Duration = Duration::from_secs(15);

/// Tyle strumieni pliku naraz wysyłamy jednej osobie: trzy przesyłki po cztery kawałki. Następny czeka na miejsce.
pub const PLIKOW_NARAZ: usize = 12;
/// Każdy strumień zajmuje najwyżej tyle wspólnego bufora. Wszystkie pliki w obie strony zostawiają w nim miejsce
/// na listy, nawet gdy nikt ich po drugiej stronie nie czyta: 2 × 12 × 2 MiB < 64 MiB.
const OKNO_STRUMIENIA: VarInt = VarInt::from_u32(2 * MIB);
const OKNO_POLACZENIA: VarInt = VarInt::from_u32(64 * MIB);
const STRUMIENI: VarInt = VarInt::from_u32(1024);
/// Tyle pamięci może zająć ktoś, kto się jeszcze nie przedstawił albo jest obcy.
const OKNO_OBCEGO: VarInt = VarInt::from_u32(256 << 10);
const STRUMIENI_OBCEGO: VarInt = VarInt::from_u32(16);

pub fn ustawienia(pokretlo: Arc<Pokretlo>) -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .stream_receive_window(OKNO_STRUMIENIA)
        .receive_window(OKNO_OBCEGO)
        .send_window(OKNO_POLACZENIA.into_inner())
        .max_concurrent_bidi_streams(STRUMIENI_OBCEGO)
        .max_concurrent_uni_streams(STRUMIENI_OBCEGO)
        .max_idle_timeout(Some(CISZA_POLACZENIA.try_into().expect("stała mieści się w zakresie")))
        .default_path_max_idle_timeout(CISZA_DROGI)
        .default_path_keep_alive_interval(PULS_DROGI)
        .congestion_controller_factory(Arc::new(Reguly(pokretlo)))
        .build()
}

/// Powitanie się udało, więc wolno przysyłać listy i pliki pełną parą.
pub fn odkrec(p: &Connection) {
    p.set_receive_window(OKNO_POLACZENIA);
    p.set_max_concurrent_bi_streams(STRUMIENI);
}
