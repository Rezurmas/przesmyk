//! Styk z pierwszym spotkaniem. Osobny, żeby próby połączeń nie musiały liczyć kodów i otwierać katalogu.

use std::sync::Arc;

use async_trait::async_trait;
use iroh::endpoint::Connection;
use spotkanie::Drzwi;
use wspolne::styki::{Cel, Spotkanie};

#[async_trait]
pub trait Obcy: Send + Sync + 'static {
    async fn obsluz(&self, p: Connection);
    fn zapukaj(&self, cel: Cel) -> Spotkanie;
    fn przyjmuj_nowych(&self, tak: bool);
    fn oglos_od_nowa(&self);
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
    fn oglos_od_nowa(&self) {
        Drzwi::oglos_od_nowa(self)
    }
}
