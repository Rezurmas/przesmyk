//! Co idzie po łączu podczas spotkania: długość w czterech bajtach i JSON. Druga strona jest obca, więc wszystko ma granice.

use iroh::endpoint::{Connection, RecvStream, SendStream};
use serde::{Deserialize, Serialize};
use wspolne::{Nr, tozsamosc::PunktPodpisany};

const NAJDLUZSZA: usize = 4096;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "co", rename_all = "snake_case")]
pub enum Wiadomosc {
    Pukam { wersja: u16, nr: Nr, drzwi: PunktPodpisany },
    /// Człowiek otworzył. Pukany najpierw zobowiązuje się do swojego klucza, a odsłania go dopiero po kluczu pukającego.
    Otwieram { drzwi: PunktPodpisany, zobowiazanie: String },
    Klucz { sas: String },
    Zgadza,
    RozniSie,
    Dom { dom: PunktPodpisany, mac: String },
}

/// Łącza już nie ma albo druga strona mówi coś, czego nie rozumiemy.
#[derive(Debug)]
pub struct Zerwane;

pub struct Pisak(pub SendStream);

impl Pisak {
    /// Oddaje wysłaną treść, bo zobowiązanie liczy się z dokładnie tych samych bajtów.
    pub async fn pisz(&mut self, w: &Wiadomosc) -> Result<Vec<u8>, Zerwane> {
        let tresc = serde_json::to_vec(w).map_err(|_| Zerwane)?;
        let mut ramka = (tresc.len() as u32).to_le_bytes().to_vec();
        ramka.extend(&tresc);
        self.0.write_all(&ramka).await.map_err(|_| Zerwane)?;
        Ok(tresc)
    }
}

/// Można porzucić w połowie czytania: to, co już przyszło, czeka w buforze.
pub struct Czytnik {
    strumien: RecvStream,
    bufor: Vec<u8>,
}

impl Czytnik {
    pub fn nowy(strumien: RecvStream) -> Self {
        Self { strumien, bufor: vec![] }
    }

    pub async fn czytaj(&mut self) -> Result<(Wiadomosc, Vec<u8>), Zerwane> {
        loop {
            if let Some((dlugosc, reszta)) = self.bufor.split_first_chunk::<4>() {
                let ile = u32::from_le_bytes(*dlugosc) as usize;
                if ile > NAJDLUZSZA {
                    return Err(Zerwane);
                }
                if let Some(tresc) = reszta.get(..ile) {
                    let tresc = tresc.to_vec();
                    self.bufor.drain(..4 + ile);
                    let w = serde_json::from_slice(&tresc).map_err(|_| Zerwane)?;
                    return Ok((w, tresc));
                }
            }
            let mut b = [0u8; 1024];
            match self.strumien.read(&mut b).await {
                Ok(Some(n)) => self.bufor.extend(b.iter().take(n)),
                _ => return Err(Zerwane),
            }
        }
    }
}

/// Połączenie, na którym padło już pierwsze zdanie.
pub struct Tor {
    pub p: Connection,
    pub pisak: Pisak,
    pub czytnik: Czytnik,
    pub nr: Nr,
    /// Dokładna treść `Pukam`, tak jak przeszła łączem.
    pub pukam: Vec<u8>,
    pub moje: PunktPodpisany,
    pub ich: PunktPodpisany,
    /// Jest tylko u pukającego, bo to pukany się zobowiązuje.
    pub zobowiazanie: Option<String>,
}
