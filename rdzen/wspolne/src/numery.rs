use std::{fmt, str::FromStr};

use data_encoding::HEXLOWER;
use rand::RngCore;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error};

macro_rules! bajty {
    ($(#[$opis:meta])* $nazwa:ident, $ile:literal) => {
        $(#[$opis])*
        #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
        pub struct $nazwa(pub [u8; $ile]);

        impl $nazwa {
            pub fn losowy() -> Self {
                let mut b = [0u8; $ile];
                rand::rng().fill_bytes(&mut b);
                Self(b)
            }
            pub fn bajty(&self) -> &[u8; $ile] {
                &self.0
            }
            pub fn z_bajtow(b: &[u8]) -> Option<Self> {
                b.try_into().ok().map(Self)
            }
            /// Osiem pierwszych znaków, do dziennika. Nigdy do rozstrzygania, czy to ten sam.
            pub fn krotko(&self) -> String {
                HEXLOWER.encode(&self.0[..4])
            }
        }
        impl fmt::Display for $nazwa {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&HEXLOWER.encode(&self.0))
            }
        }
        impl fmt::Debug for $nazwa {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}({})", stringify!($nazwa), self.krotko())
            }
        }
        impl FromStr for $nazwa {
            type Err = anyhow::Error;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                let b = HEXLOWER.decode(s.trim().to_ascii_lowercase().as_bytes())?;
                Self::z_bajtow(&b).ok_or_else(|| anyhow::anyhow!("zła długość"))
            }
        }
        impl Serialize for $nazwa {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.serialize_str(&HEXLOWER.encode(&self.0))
            }
        }
        impl<'de> Deserialize<'de> for $nazwa {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                let s = String::deserialize(d)?;
                s.parse().map_err(|_| D::Error::custom(concat!("zły zapis: ", stringify!($nazwa))))
            }
        }
    };
}

bajty!(
    /// Niepowtarzalny numer listu, paczki plików albo połączenia. Losuje go ten, kto coś tworzy.
    Nr, 16
);
bajty!(
    /// Klucz publiczny Ed25519. Dla ludzi to tożsamość Przesmyku, dla iroh identyfikator punktu.
    Klucz, 32
);

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn zapis_i_odczyt() {
        let n = Nr::losowy();
        assert_eq!(n, n.to_string().parse().unwrap());
        assert_eq!(n, serde_json::from_str(&serde_json::to_string(&n).unwrap()).unwrap());
        assert!("abc".parse::<Nr>().is_err());
        assert!(serde_json::from_str::<Klucz>(&format!("\"{n}\"")).is_err(), "numer listu nie może udawać klucza");
    }
}
