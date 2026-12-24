//! Styk z pierwszym spotkaniem. Osobny, żeby próby połączeń nie musiały liczyć kodów i otwierać katalogu.

use std::sync::Arc;

use async_trait::async_trait;
use iroh::{RelayUrl, endpoint::Connection};
use spotkanie::Drzwi;
use wspolne::styki::{Cel, Spotkanie};

#[async_trait]
pub trait Obcy: Send + Sync + 'static {
    async fn obsluz(&self, p: Connection);
    fn zapukaj(&self, cel: Cel) -> Spotkanie;
    fn przyjmuj_nowych(&self, tak: bool);
    fn moj_przekaznik(&self, url: RelayUrl);
}

#[async_trait]
impl Obcy for Arc<Drzwi> {
    async fn obsluz(&self, p: Connection) {
        Drzwi::obsluz(self, p).await
    }
    fn zapukaj(&self, cel: Cel) -> Spotkanie {
        Drzwi::zapukaj(self, cel)
    }
    fn przyjmuj_nowych(&self, tak: bool) {
        Drzwi::przyjmuj_nowych(self, tak)
    }
    fn moj_przekaznik(&self, url: RelayUrl) {
        Drzwi::moj_przekaznik(self, url)
    }
}
