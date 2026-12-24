//! Strumień wysyłający, który porzucony w połowie zrywa się zamiast udawać, że doszedł cały.

use std::ops::{Deref, DerefMut};

use noq::SendStream;

use crate::ramka::KOD_PRZERWANE;

/// Zwykły `SendStream` przy porzuceniu wysyła poprawny koniec, więc urwany list wyglądałby na kompletny.
pub struct Zrywany {
    s: SendStream,
    zakonczony: bool,
}

impl Zrywany {
    pub fn nowy(s: SendStream) -> Self {
        Self { s, zakonczony: false }
    }

    pub fn zakoncz(&mut self) {
        self.zakonczony |= self.s.finish().is_ok();
    }

    pub fn zakonczony(&self) -> bool {
        self.zakonczony
    }
}

impl Deref for Zrywany {
    type Target = SendStream;
    fn deref(&self) -> &SendStream {
        &self.s
    }
}

impl DerefMut for Zrywany {
    fn deref_mut(&mut self) -> &mut SendStream {
        &mut self.s
    }
}

impl Drop for Zrywany {
    fn drop(&mut self) {
        if !self.zakonczony {
            let _ = self.s.reset(KOD_PRZERWANE);
        }
    }
}
