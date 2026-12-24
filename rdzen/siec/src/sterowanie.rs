//! Krótkie wiadomości między programami, których nie widzi silnik. Każda idzie własnym strumieniem.

use std::time::Duration;

use bytes::Bytes;
use iroh::endpoint::Connection;
use serde::{Deserialize, Serialize};
use tokio::time::timeout;
use wspolne::styki::Przeszkoda;

use crate::{lacze::PRIORYTET_LISTU, ramka, strumien::Zrywany};

pub const GRANICA: usize = 32 << 10;
const NAJDLUZEJ: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "co", rename_all = "snake_case")]
pub enum Sterowanie {
    /// Połączenie, którym to przyszło, jest główne.
    Glowne { kolejny: u64 },
    /// Przeniosłem się do innego przekaźnika albo zmierzyłem czasy od nowa.
    Przekaznik { kolejny: u64, url: String, czasy: Vec<(String, u32)> },
    /// Co u mnie zamyka teraz drogę wprost.
    Przeszkoda { kolejny: u64, jaka: Option<Przeszkoda> },
    /// Jesteś tam? Odpowiedzią jest samo potwierdzenie odebrania pakietu.
    Puls,
    /// Z nowszej wersji programu.
    #[serde(other)]
    Nieznane,
}

/// Prawda, gdy druga strona potwierdziła odebranie. Zgubiona wiadomość nic nie psuje: ogłoszenia są powtarzane,
/// a przekaźnik przychodzi też w powitaniu.
pub async fn wyslij(p: &Connection, co: &Sterowanie) -> bool {
    let Ok(tresc) = serde_json::to_vec(co) else { return false };
    let wysylka = async {
        let Ok((s, _odpowiedzi_nie_bedzie)) = p.open_bi().await else { return false };
        let mut s = Zrywany::nowy(s);
        let _ = s.set_priority(PRIORYTET_LISTU);
        let wyslane = ramka::wyslij(&mut s, Some(ramka::STEROWANIE), Bytes::from(tresc), GRANICA).await.is_ok();
        wyslane && s.stopped().await.is_ok()
    };
    timeout(NAJDLUZEJ, wysylka).await.unwrap_or(false)
}
