//! Wspólny sekret i to, co z niego widzi człowiek. Kolejność i zobowiązanie są takie jak w weryfikacji urządzeń Matrix.
//!
//! Ktoś w środku musiałby prowadzić dwie rozmowy z własnymi kluczami. Zobowiązanie zmusza go do wybrania kluczy, zanim
//! pozna cudze, więc nie może szukać takich, które dadzą po obu stronach te same słowa. Zostaje mu jeden ślepy strzał.

use data_encoding::HEXLOWER;
use vodozemac::{
    Curve25519PublicKey,
    sas::{EstablishedSas, Mac, Sas},
};
use wspolne::{Nr, kod::trzy_slowa, tozsamosc::PunktPodpisany};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rola {
    Pukajacy,
    Pukany,
}

impl Rola {
    pub fn druga(self) -> Self {
        if self == Self::Pukajacy { Self::Pukany } else { Self::Pukajacy }
    }
}

pub fn zobowiazanie(klucz: &Curve25519PublicKey, pukam: &[u8]) -> String {
    let mut h = blake3::Hasher::new_derive_key("przesmyk 1 zobowiazanie");
    h.update(klucz.as_bytes()).update(pukam);
    h.finalize().to_hex().to_string()
}

pub struct Wspolne {
    sas: EstablishedSas,
    /// Wszystko, co ma być takie samo po obu stronach. Każda różnica zmienia słowa.
    opis: String,
    rola: Rola,
}

impl Wspolne {
    /// `None`: klucz drugiej strony jest zepsuty i dałby sekret, który zna każdy.
    pub fn nowe(moj: Sas, ich: Curve25519PublicKey, rola: Rola, nr: &Nr, moje: &PunktPodpisany, cudze: &PunktPodpisany) -> Option<Self> {
        let ja = strona(moje, &moj.public_key());
        let sas = moj.diffie_hellman(ich).ok()?;
        let oni = strona(cudze, &ich);
        let (pukajacy, pukany) = if rola == Rola::Pukajacy { (ja, oni) } else { (oni, ja) };
        Some(Self { sas, opis: format!("{nr}|{pukajacy}|{pukany}"), rola })
    }

    fn bajty<const N: usize>(&self, cel: &str) -> [u8; N] {
        let b = self.sas.bytes_raw(&format!("przesmyk 1 {cel}|{}", self.opis), N).unwrap_or_default();
        b.try_into().expect("biblioteka oddaje tyle, o ile prosimy, a prosimy o mało")
    }

    pub fn slowa(&self) -> [String; 3] {
        trzy_slowa(&self.bajty("slowa")).map(str::to_owned)
    }

    /// Z tego rysuje się wspólna wycinanka.
    pub fn wspolny(&self) -> String {
        HEXLOWER.encode(&self.bajty::<32>("wycinanka"))
    }

    fn o_domu(&self, czyj: Rola, dom: &PunktPodpisany) -> (String, String) {
        let tresc = format!("{}|{}|{}|{}|{}|{}", dom.klucz, dom.punkt, dom.wersja, dom.wydany, dom.wazny_do, dom.podpis);
        (tresc, format!("przesmyk 1 dom {czyj:?}|{}", self.opis))
    }

    pub fn mac(&self, dom: &PunktPodpisany) -> String {
        let (tresc, cel) = self.o_domu(self.rola, dom);
        self.sas.calculate_mac(&tresc, &cel).to_base64()
    }

    pub fn sprawdz_mac(&self, dom: &PunktPodpisany, mac: &str) -> bool {
        let (tresc, cel) = self.o_domu(self.rola.druga(), dom);
        Mac::from_base64(mac).is_ok_and(|m| self.sas.verify_mac(&tresc, &cel, &m).is_ok())
    }
}

fn strona(p: &PunktPodpisany, sas: &Curve25519PublicKey) -> String {
    format!("{}|{}|{}", p.klucz, p.punkt, sas.to_base64())
}
