//! Próba listów. Dwa osobne programy wymieniają tysiące pytań i odpowiedzi w obie strony, a ich procesy giną
//! w losowych chwilach i dokładnie na granicach zapisu. Na końcu obie bazy muszą zgadzać się co do jednego listu.
//!
//! `cargo run -p proby --features granice -- [ile listów] [ziarno]`, najpierw `cargo build -p przesmyk-mcp`.
//! `cargo run -p proby --features granice -- dlugo <minuty> [ziarno]` trzyma jedno połączenie godzinami i usypia programy.

mod dlugo;
mod komputer;
mod nadzorca;
mod rozmowa;

use std::path::Path;

use anyhow::{Context, Result};

fn main() -> Result<()> {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let tokio = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    if let [co, folder, przekaznik] = &a[..]
        && co == "komputer"
    {
        return tokio.block_on(komputer::dzialaj(Path::new(folder), przekaznik));
    }
    let dlugo = a.first().is_some_and(|s| s == "dlugo");
    let a = &a[usize::from(dlugo)..];
    let liczba = |i: usize| a.get(i).map(|s| s.parse::<u64>().context("to nie jest liczba")).transpose();
    let ziarno = liczba(1)?.unwrap_or_else(|| rand::random_range(0..1_000_000));
    tokio.block_on(async {
        if dlugo { dlugo::badaj(liczba(0)?.unwrap_or(60), ziarno).await } else { nadzorca::pilnuj(liczba(0)?.unwrap_or(1_000), ziarno).await }
    })
}
