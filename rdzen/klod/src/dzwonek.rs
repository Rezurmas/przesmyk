//! Dzwonek: jedno zdanie do otwartej rozmowy. Śpiącą budzi, a pracująca przeczyta je między swoimi krokami.

use std::{os::windows::io::AsRawHandle as _, time::Duration};

use serde_json::json;
use tokio::{
    io::{AsyncReadExt as _, AsyncWriteExt as _},
    net::windows::named_pipe::{ClientOptions, NamedPipeClient},
    time::{Instant, sleep, timeout},
};
use windows_sys::Win32::{Foundation::ERROR_PIPE_BUSY, System::Pipes::GetNamedPipeServerProcessId};
use wspolne::{
    Nr,
    rura::{Skrzynka, moj_sid, sid_procesu},
    styki::BladKlod,
};

/// Tyle trzymamy połączenie. Zerwane od razu bywało, że nie dochodziło.
const TRZYMAJ: Duration = Duration::from_millis(1500);

pub async fn zadzwon(dokad: &Skrzynka, zdanie: &str) -> Result<(), BladKlod> {
    let mut s = polacz(&dokad.gniazdo).await?;
    let nr = &Nr::losowy().to_string()[..16];
    let linie = format!(
        "{}\n{}\n",
        json!({"type": "auth", "token": dokad.zeton}),
        json!({"type": "user", "from": "przesmyk", "msg_id": nr, "message": {"role": "user", "content": zdanie}})
    );
    if s.write_all(linie.as_bytes()).await.is_err() {
        return Err(BladKlod::RozmowaZamknieta);
    }
    // Na dobry dzwonek nikt nie odpowiada. Zerwanie od razu znaczy, że tej rozmowy już nie ma, a potok ma ktoś inny.
    let mut b = [0u8; 256];
    match timeout(TRZYMAJ, s.read(&mut b)).await {
        Err(_) => Ok(()),
        Ok(Ok(n)) if n > 0 => Ok(()),
        Ok(_) => Err(BladKlod::RozmowaZamknieta),
    }
}

async fn polacz(gniazdo: &str) -> Result<NamedPipeClient, BladKlod> {
    let do_kiedy = Instant::now() + Duration::from_secs(2);
    let s = loop {
        match ClientOptions::new().open(gniazdo) {
            Ok(s) => break s,
            Err(e) if e.raw_os_error() == Some(ERROR_PIPE_BUSY as i32) && Instant::now() < do_kiedy => sleep(Duration::from_millis(30)).await,
            Err(_) => return Err(BladKlod::RozmowaZamknieta),
        }
    };
    let mut pid = 0;
    // SAFETY: uchwyt należy do żywego klienta potoku, a `pid` jest nasz
    let jest = unsafe { GetNamedPipeServerProcessId(s.as_raw_handle(), &mut pid) } != 0;
    // Potok o tej nazwie mógłby po zamknięciu rozmowy założyć inny użytkownik komputera
    match (jest.then(|| sid_procesu(pid)), moj_sid()) {
        (Some(Ok(jego)), Ok(moj)) if jego == moj => Ok(s),
        _ => Err(BladKlod::RozmowaZamknieta),
    }
}
