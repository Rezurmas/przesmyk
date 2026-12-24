//! Miejsca, w których próba może zabić program: tuż przed trwałym zapisem, tuż po nim i tuż po potwierdzeniu.
//! W zwykłym programie to puste wywołania.

#[derive(Clone, Copy, Debug)]
pub enum Granica {
    PrzedZapisem,
    PoZapisie,
    PoPotwierdzeniu,
}

#[cfg(not(feature = "granice"))]
#[inline(always)]
pub fn granica(_: Granica) {}

/// `PRZESMYK_PADNIJ=przed:17` zabija proces przy siedemnastym przejściu przez to miejsce, bez sprzątania.
#[cfg(feature = "granice")]
pub fn granica(g: Granica) {
    use std::sync::{
        LazyLock,
        atomic::{AtomicU64, Ordering},
    };
    static PLAN: LazyLock<Option<(String, u64)>> = LazyLock::new(|| {
        let v = std::env::var("PRZESMYK_PADNIJ").ok()?;
        let (g, n) = v.split_once(':')?;
        Some((g.to_owned(), n.parse().ok()?))
    });
    static ILE: AtomicU64 = AtomicU64::new(0);
    let nazwa = match g {
        Granica::PrzedZapisem => "przed",
        Granica::PoZapisie => "po",
        Granica::PoPotwierdzeniu => "potwierdzenie",
    };
    if let Some((g, n)) = &*PLAN
        && g == nazwa
        && ILE.fetch_add(1, Ordering::Relaxed) + 1 == *n
    {
        std::process::abort();
    }
}
