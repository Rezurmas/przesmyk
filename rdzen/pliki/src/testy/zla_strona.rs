//! Nadawca, który nie trzyma się umowy.

use super::*;
use crate::{
    protokol::{Kawalek, Naglowek, OdNadawcy, OdOdbiorcy, Rodzaj, ZAPISANY, ZLA_SUMA},
    spis::{Spis, Uklad, Wpis, spakuj, testy::wpis, wersja_spisu},
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wspolne::styki::Strumien;

pub struct Zly {
    pub l: Arc<Lacze>,
    pub naglowek: Naglowek,
    pub json: Vec<u8>,
    pub uklad: Uklad,
    pub tresc: Vec<u8>,
}

impl Zly {
    /// Treść każdego pliku to jego numer powtórzony tyle razy, ile plik ma bajtów.
    pub fn nowy(l: Arc<Lacze>, nr: Nr, kawalek: u32, wpisy: Vec<Wpis>) -> Self {
        let mut tresc = vec![];
        for (i, w) in wpisy.iter().enumerate() {
            tresc.extend(std::iter::repeat_n(i as u8, w.bajty.unwrap_or(0).min(1 << 20) as usize));
        }
        let uklad = Uklad::nowy(&wpisy, kawalek).unwrap();
        let json = Spis { stemple: String::new(), wpisy }.zapis();
        let naglowek = Naglowek { rodzaj: Rodzaj::Sterujacy, nr, proba: rand::random(), wersja: wersja_spisu(&json) };
        Self { l, naglowek, json, uklad, tresc }
    }

    pub async fn odpowiedz(s: &mut Strumien) -> OdOdbiorcy {
        loop {
            let o = OdOdbiorcy::czytaj(&mut s.czytaj);
            match tokio::time::timeout(Duration::from_secs(10), o).await.expect("odbiorca milczy") {
                Ok(OdOdbiorcy::Pracuje | OdOdbiorcy::Postep(_)) => {}
                w => return w.expect("odbiorca zerwał"),
            }
        }
    }

    pub async fn zacznij(&self) -> (Strumien, OdOdbiorcy) {
        let mut s = self.l.surowy().await;
        s.pisz.write_all(&self.naglowek.bajty()).await.unwrap();
        let mut o = Self::odpowiedz(&mut s).await;
        if o == OdOdbiorcy::DajSpis {
            s.pisz.write_all(&OdNadawcy::Spis(spakuj(&self.json).unwrap()).bajty()).await.unwrap();
            o = Self::odpowiedz(&mut s).await;
        }
        (s, o)
    }

    pub async fn dane(&self) -> Strumien {
        let mut s = self.l.surowy().await;
        s.pisz.write_all(&Naglowek { rodzaj: Rodzaj::Dane, ..self.naglowek }.bajty()).await.unwrap();
        s
    }

    pub fn kawalek(&self, i: u32) -> (Kawalek, Vec<u8>) {
        let od = i as usize * self.uklad.dlugosc(0);
        let d = self.tresc[od..od + self.uklad.dlugosc(i)].to_vec();
        (Kawalek { numer: i, spakowany: false, dlugosc: d.len() as u32, suma: *blake3::hash(&d).as_bytes() }, d)
    }

    /// Odpowiedź odbiorcy albo `None`, gdy zerwał strumień.
    pub async fn poslij(s: &mut Strumien, (k, d): (Kawalek, Vec<u8>)) -> Option<u8> {
        s.pisz.write_all(&[k.bajty(), d].concat()).await.ok()?;
        tokio::time::timeout(Duration::from_secs(10), s.czytaj.read_u8()).await.expect("odbiorca milczy").ok()
    }

    /// Cała paczka z takim spisem, jaki sobie wymyśliliśmy.
    pub async fn wszystko(&self) -> OdOdbiorcy {
        let (mut s, o) = self.zacznij().await;
        if !matches!(o, OdOdbiorcy::Mapa(_)) {
            return o;
        }
        let mut d = self.dane().await;
        for i in 0..self.uklad.kawalkow() {
            assert_eq!(Self::poslij(&mut d, self.kawalek(i)).await, Some(ZAPISANY));
        }
        s.pisz.write_all(&OdNadawcy::Koniec.bajty()).await.unwrap();
        Self::odpowiedz(&mut s).await
    }
}

pub async fn odbiorca(f: &Folder, kawalek: u32, wpisy: &[Wpis]) -> (Strona, Paczka, PathBuf) {
    let b = Strona::nowa(f, "stan-b", kawalek);
    let bajty = wpisy.iter().filter_map(|w| w.bajty).fold(0, u64::saturating_add);
    let wierzch: Vec<_> = wpisy.iter().filter(|w| w.rodzic == 0).collect();
    let nazwa = crate::nazwy::paczki(&wierzch[0].nazwa, wierzch.len());
    let co = Paczka { nr: Nr::losowy(), nazwa, plikow: wpisy.len() as u64, bajty, do_pytania: None };
    let cel = f.0.join("pobrane");
    b.p.przyjmij(b.ja, co.clone(), cel.clone()).await.unwrap();
    (b, co, cel)
}

#[tokio::test(flavor = "multi_thread")]
async fn przeklamany_kawalek_odrzucony() {
    let f = Folder::nowy("przeklamany");
    let wpisy = vec![wpis(0, "a.bin", Some(3000))];
    let (mut b, co, cel) = odbiorca(&f, 1000, &wpisy).await;
    let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 1000, wpisy);
    let (mut s, o) = z.zacznij().await;
    assert_eq!(o, OdOdbiorcy::Mapa(vec![0]));
    let mut d = z.dane().await;
    let (k, mut dane) = z.kawalek(1);
    dane[5] ^= 1;
    assert_eq!(Zly::poslij(&mut d, (k, dane)).await, Some(ZLA_SUMA));
    // Nic nie trafiło na dysk ani do mapy, a prawdziwy kawałek wchodzi tym samym strumieniem.
    assert_eq!(drzewo(&cel).iter().filter(|(_, t)| t.is_some()).count(), 0);
    for i in 0..3 {
        assert_eq!(Zly::poslij(&mut d, z.kawalek(i)).await, Some(ZAPISANY));
    }
    s.pisz.write_all(&OdNadawcy::Koniec.bajty()).await.unwrap();
    assert_eq!(Zly::odpowiedz(&mut s).await, OdOdbiorcy::Cala);
    assert_eq!(fs::read(&b.odebrana().await[0]).unwrap(), z.tresc);
}

/// Przez domowe łącze kawałek leci kilka sekund, więc postęp musi rosnąć też w jego trakcie.
#[tokio::test(flavor = "multi_thread")]
async fn postep_rosnie_w_trakcie_kawalka() {
    let f = Folder::nowy("w-trakcie");
    let wpisy = vec![wpis(0, "a.bin", Some(3000))];
    let (mut b, co, _) = odbiorca(&f, 1000, &wpisy).await;
    let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 1000, wpisy);
    let (mut s, _) = z.zacznij().await;
    let mut widac = async |ile: u64| {
        b.czekaj_na(&format!("postęp {ile}"), |z| matches!(z, ZdarzeniePlikow::Postep { zrobione, .. } if *zrobione == ile)).await;
        // Nadawca pokazuje to samo
        while OdOdbiorcy::czytaj(&mut s.czytaj).await.unwrap() != OdOdbiorcy::Postep(ile) {}
    };
    widac(0).await;
    let (mut d, mut e) = (z.dane().await, z.dane().await);
    let (k, tresc) = z.kawalek(0);
    d.pisz.write_all(&[k.bajty(), tresc[..250].to_vec()].concat()).await.unwrap();
    widac(250).await;
    // Spakowany liczy się tak, jakby już był rozpakowany
    let (k, tresc) = z.kawalek(1);
    let paczka = zstd::bulk::compress(&tresc, 1).unwrap();
    let k = Kawalek { spakowany: true, dlugosc: paczka.len() as u32, ..k };
    e.pisz.write_all(&[k.bajty(), paczka[..paczka.len() / 2].to_vec()].concat()).await.unwrap();
    widac(250 + 1000 * (paczka.len() / 2) as u64 / paczka.len() as u64).await;
    // Zerwany strumień zabiera ze sobą to, co przyniósł
    drop(e);
    widac(250).await;
    d.pisz.write_all(&z.kawalek(0).1[250..]).await.unwrap();
    assert_eq!(d.czytaj.read_u8().await.unwrap(), ZAPISANY);
    widac(1000).await;
}

/// Ten sam kawałek przysyłany w kółko, za każdym razem inny.
#[tokio::test(flavor = "multi_thread")]
async fn powtarzany_kawalek_liczy_sie_raz() {
    let f = Folder::nowy("powtarzany");
    let wpisy = vec![wpis(0, "a.bin", Some(3000))];
    let (mut b, co, _) = odbiorca(&f, 1000, &wpisy).await;
    let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 1000, wpisy);
    let (mut s, _) = z.zacznij().await;
    let mut d = z.dane().await;
    for i in 0..20 {
        let tresc = vec![i; 1000];
        let k = Kawalek { suma: *blake3::hash(&tresc).as_bytes(), ..z.kawalek(0).0 };
        assert_eq!(Zly::poslij(&mut d, (k, tresc)).await, Some(ZAPISANY));
    }
    for i in 0..3 {
        assert_eq!(Zly::poslij(&mut d, z.kawalek(i)).await, Some(ZAPISANY));
    }
    s.pisz.write_all(&OdNadawcy::Koniec.bajty()).await.unwrap();
    assert_eq!(Zly::odpowiedz(&mut s).await, OdOdbiorcy::Cala);
    let gotowy = loop {
        match b.z.recv().await.unwrap() {
            ZdarzeniePlikow::Postep { zrobione, bajty, .. } => assert!(zrobione <= bajty, "{zrobione} z {bajty}"),
            ZdarzeniePlikow::Odebrana { gdzie, .. } => break gdzie,
            _ => {}
        }
    };
    assert_eq!(fs::read(&gotowy[0]).unwrap(), z.tresc);
}

#[tokio::test(flavor = "multi_thread")]
async fn bomba_zstd_odrzucona() {
    let f = Folder::nowy("bomba");
    let wpisy = vec![wpis(0, "a.bin", Some(3000))];
    let (b, co, _) = odbiorca(&f, 1000, &wpisy).await;
    let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 1000, wpisy);
    let (_s, _) = z.zacznij().await;
    let mut d = z.dane().await;
    let bomba = zstd::bulk::compress(&vec![0; 50 << 20], 19).unwrap();
    let mala = zstd::bulk::compress(&vec![0; 1001], 19).unwrap();
    for b in [mala, bomba] {
        let k = Kawalek { numer: 0, spakowany: true, dlugosc: b.len() as u32, suma: *blake3::hash(&[0; 1000]).as_bytes() };
        let odp = Zly::poslij(&mut d, (k, b)).await;
        assert!(odp == Some(ZLA_SUMA) || odp.is_none(), "{odp:?}");
        d = z.dane().await;
    }
    // Uczciwie spakowany przechodzi.
    let zera = zstd::bulk::compress(&z.kawalek(0).1, 3).unwrap();
    let k = Kawalek { spakowany: true, dlugosc: zera.len() as u32, ..z.kawalek(0).0 };
    assert_eq!(Zly::poslij(&mut d, (k, zera)).await, Some(ZAPISANY));
}

#[tokio::test(flavor = "multi_thread")]
async fn cudza_paczka_odrzucona() {
    let f = Folder::nowy("cudza");
    let wpisy = vec![wpis(0, "a.bin", Some(3000))];
    let (b, co, cel) = odbiorca(&f, 1000, &wpisy).await;
    let obcy = Klucz([9; 32]);
    let z = Zly::nowy(Lacze::nowe(b.dyn_(), obcy), co.nr, 1000, wpisy.clone());
    assert_eq!(z.zacznij().await.1, OdOdbiorcy::Nieznana, "ktoś inny z tym samym numerem");
    assert_eq!(Zly::poslij(&mut z.dane().await, z.kawalek(0)).await, None);
    assert_eq!(b.p.przyjmij(obcy, co.clone(), cel.clone()).await, Err(BladPlikow::ZlySpis));
    let inny = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), Nr::losowy(), 1000, wpisy.clone());
    assert_eq!(inny.zacznij().await.1, OdOdbiorcy::Nieznana, "ta sama osoba bez zgody na tę paczkę");
    // Dane bez strumienia sterującego też nie wchodzą.
    let swoj = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 1000, wpisy);
    assert_eq!(Zly::poslij(&mut swoj.dane().await, swoj.kawalek(0)).await, None);
    assert_eq!(drzewo(&cel).iter().filter(|(_, t)| t.is_some()).count(), 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn wiecej_niz_w_zgodzie_odrzucone() {
    for wpisy in [
        vec![wpis(0, "a.bin", Some(3001))],
        vec![wpis(0, "a.bin", Some(1)), wpis(0, "b.bin", Some(1))],
        vec![wpis(0, "a.bin", Some(u64::MAX)), wpis(0, "b.bin", Some(2))],
    ] {
        let f = Folder::nowy("wiecej");
        let (mut b, co, cel) = odbiorca(&f, 1000, &[wpis(0, "a.bin", Some(3000))]).await;
        let json = Spis { stemple: String::new(), wpisy }.zapis();
        let z = Zly::nowy(Lacze::nowe(b.dyn_(), b.ja), co.nr, 1000, vec![]);
        let z = Zly { naglowek: Naglowek { wersja: wersja_spisu(&json), ..z.naglowek }, json, ..z };
        assert_eq!(z.zacznij().await.1, OdOdbiorcy::ZlySpis);
        let e = b.czekaj_na("przerwana", |_| true).await;
        assert_eq!(e, ZdarzeniePlikow::Przerwana { nr: co.nr, blad: BladPlikow::ZlySpis });
        assert_eq!(resztki(&cel), [""; 0]);
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn smieci_i_cisza_nie_wieszaja_odbiorcy() {
    let f = Folder::nowy("smieci");
    let u = Ustawienia { cisza: Duration::from_millis(600), naglowek: Duration::from_millis(300), ..ustawienia(1000) };
    let b = Strona::z(&f, "stan-b", u);
    let wpisy = vec![wpis(0, "a.bin", Some(3000))];
    let co = Paczka { nr: Nr::losowy(), nazwa: "a.bin".into(), plikow: 1, bajty: 3000, do_pytania: None };
    b.p.przyjmij(b.ja, co.clone(), f.0.join("pobrane")).await.unwrap();
    let l = Lacze::nowe(b.dyn_(), b.ja);
    // Sam początek nagłówka, przypadkowe bajty, a potem poprawna paczka, w której nadawca nagle milknie.
    let mut nic = l.surowy().await;
    nic.pisz.write_all(&[1, 0, 5]).await.unwrap();
    let mut smieci = l.surowy().await;
    smieci.pisz.write_all(&losowe(500)).await.unwrap();
    let z = Zly::nowy(l.clone(), co.nr, 1000, wpisy);
    let (_cichy, o) = z.zacznij().await;
    assert!(matches!(o, OdOdbiorcy::Mapa(_)));
    let _dane = z.dane().await;
    tokio::time::timeout(Duration::from_secs(5), l.ucichnij()).await.expect("odbiorca trzyma martwe strumienie");
    // Nic złego się nie stało: ta sama paczka dalej wchodzi.
    assert_eq!(z.wszystko().await, OdOdbiorcy::Cala);
}
