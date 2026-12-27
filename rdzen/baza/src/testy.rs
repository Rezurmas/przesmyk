use wspolne::{
    Klucz, Nr,
    okno::{Kierunek, Strona, Tryb, TypSprawy},
    protokol::{Odmowa, Paczka, Tresc, UOdbiorcy, Zalacznik},
    styki::PunktZnany,
};

use super::*;

fn osoba(b: &Baza, klucz: Klucz, imie: &str) -> i64 {
    let p = |w| PunktZnany { punkt: Klucz::losowy(), wersja: w };
    b.widok()
        .dodaj_osobe(&NowaOsoba {
            klucz,
            kod: "Nocna Wydra 1193".into(),
            imie: imie.into(),
            dom: p(3),
            drzwi: p(3),
            przekaznik: None,
            strona: Strona::Lewa,
            poznany: 1,
        })
        .unwrap()
}

fn pytanie(osoba: i64, kierunek: Kierunek, stan: StanPytania) -> Pytanie {
    Pytanie {
        id: 0,
        nr: Nr::losowy(),
        osoba,
        kierunek,
        kolejny: 1,
        kiedy: 5,
        tekst: "ćma".into(),
        zalaczniki: vec![Zalacznik { paczka: Nr::losowy(), nazwa: "a.txt".into(), bajty: 3 }],
        stan,
        sesja: Some("s".into()),
        folder: Some("C:\\projekt ż".into()),
        zgoda: 1,
        wynik: None,
        odpowiedz: None,
        postep: None,
        zmiana: 5,
    }
}

#[test]
fn zapis_calosci_albo_niczego() {
    let mut b = Baza::w_pamieci().unwrap();
    let id = osoba(&b, Klucz::losowy(), "Ola");
    let r: Result<()> = b.zapisz(|w| {
        w.wyslij(id, Nr::losowy(), &Tresc::PaczkaCala { paczka: Nr::losowy() }, 1, 2)?;
        bail!("awaria w połowie")
    });
    assert!(r.is_err());
    assert!(b.widok().wychodzace(id).unwrap().is_empty());
    // Numer nieudanego listu nie przepadł, więc nie ma dziury
    let w = b.zapisz(|w| w.wyslij(id, Nr::losowy(), &Tresc::PaczkaCala { paczka: Nr::losowy() }, 1, 2)).unwrap();
    assert_eq!(w.kolejny, 1);
}

#[test]
fn numer_jest_nowy_tylko_raz_takze_po_usunieciu_osoby() {
    let mut b = Baza::w_pamieci().unwrap();
    let (k, n) = (Klucz::losowy(), Nr::losowy());
    let id = osoba(&b, k, "Ola");
    assert!(b.zapisz(|w| w.nowy_numer(&k, &n)).unwrap());
    assert!(!b.zapisz(|w| w.nowy_numer(&k, &n)).unwrap());
    assert!(b.zapisz(|w| w.nowy_numer(&Klucz::losowy(), &n)).unwrap(), "ten sam numer od innej osoby to inny list");
    b.zapisz(|w| w.usun_osobe(id)).unwrap();
    osoba(&b, k, "Ola");
    assert!(!b.zapisz(|w| w.nowy_numer(&k, &n)).unwrap());
}

#[test]
fn wszystko_wraca_takie_samo() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let id = osoba(&b, Klucz::losowy(), "Ola");
    for &stan in StanPytania::WSZYSTKIE {
        for kier in [Kierunek::Od, Kierunek::Do] {
            let mut p = pytanie(id, kier, stan);
            p.id = w.dodaj_pytanie(&p).unwrap();
            assert_eq!(w.pytanie(kier, id, &p.nr).unwrap().unwrap(), p);
            w.postep_pytania(p.id, UOdbiorcy::CzytaClaude).unwrap();
            w.zakoncz_pytanie(p.id, StanPytania::Koniec, WynikPytania::Odpowiedz, Some("tak"), 9).unwrap();
            let q = w.pytanie(kier, id, &p.nr).unwrap().unwrap();
            assert_eq!((q.stan, q.wynik, q.zmiana), (StanPytania::Koniec, Some(WynikPytania::Odpowiedz), 9));
            assert_eq!((q.odpowiedz.as_deref(), q.postep), (Some("tak"), Some(UOdbiorcy::CzytaClaude)));
        }
    }
    for &stan in StanPaczki::WSZYSTKIE {
        let p = PaczkaWBazie {
            co: Paczka { nr: Nr::losowy(), nazwa: "zdjęcia".into(), plikow: 3, bajty: 1 << 40, do_pytania: Some(Nr::losowy()) },
            osoba: id,
            kierunek: Kierunek::Do,
            stan,
            kiedy: 4,
            sciezki: vec!["C:\\a ą".into()],
            sesja: None,
        };
        w.dodaj_paczke(&p).unwrap();
        assert_eq!(w.paczka(&p.co.nr).unwrap().unwrap(), p);
        assert_eq!(w.otwarte_paczki().unwrap().contains(&p), stan.otwarta(), "{stan:?}");
    }
    let t = Tresc::Odmowa { na: Nr::losowy(), powod: Odmowa::Odrzucone };
    let l = w.wyslij(id, Nr::losowy(), &t, 5, 7).unwrap();
    assert_eq!(w.wychodzacy(&l.nr).unwrap().unwrap(), l);
    assert_eq!(w.wychodzace(id).unwrap(), vec![l.clone()]);
    assert_eq!(w.wygasle(6).unwrap(), vec![]);
    assert_eq!(w.wygasle(7).unwrap(), vec![l.clone()]);
    assert!(w.usun_wychodzacy(&l.nr).unwrap() && !w.usun_wychodzacy(&l.nr).unwrap());

    w.ustaw("limity", &wspolne::okno::Limity { na_godzine: 1, na_dobe: 2 }).unwrap();
    assert_eq!(w.ustawienie::<wspolne::okno::Limity>("limity").unwrap().unwrap().na_dobe, 2);
    assert_eq!(w.ustawienie::<u32>("limity").unwrap(), None);
}

#[test]
fn sprawa_znika_razem_ze_stanem() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let id = osoba(&b, Klucz::losowy(), "Ola");
    for typ in
        [TypSprawy::Pytanie, TypSprawy::Odpowiedz, TypSprawy::Dosc, TypSprawy::Sprawdz, TypSprawy::Wygasl, TypSprawy::Wyslac, TypSprawy::BezPliku]
    {
        let moje = typ == TypSprawy::Odpowiedz;
        let p = pytanie(id, if moje { Kierunek::Do } else { Kierunek::Od }, StanPytania::Czlowiek);
        let p = Pytanie { id: w.dodaj_pytanie(&p).unwrap(), ..p };
        let s = SprawaWBazie { id: 0, typ, osoba: id, nr: p.nr, kiedy: 1, tekst: "t".into(), pod: None, rozmowa: None, dane: None };
        let n = w.dodaj_sprawe(&s).unwrap();
        assert_eq!(w.dodaj_sprawe(&SprawaWBazie { tekst: "nowszy".into(), ..s }).unwrap(), n, "ta sama sprawa nie mnoży się");
        assert_eq!(w.sprawa(n).unwrap().unwrap().tekst, "nowszy");
        if moje {
            // Pytanie drugiej osoby o tym samym numerze to inne pytanie
            let cudze = w.dodaj_pytanie(&Pytanie { nr: p.nr, ..pytanie(id, Kierunek::Od, StanPytania::Czlowiek) }).unwrap();
            w.stan_pytania(cudze, StanPytania::Koniec, 2).unwrap();
            assert!(w.sprawa(n).unwrap().is_some(), "zgoda na odczyt odpowiedzi zniknęła z cudzym pytaniem");
        }
        w.stan_pytania(p.id, StanPytania::Koniec, 2).unwrap();
        assert_eq!(w.sprawa(n).unwrap(), None, "{typ:?}");
    }
}

#[test]
fn usuniecie_osoby_zabiera_wszystko_a_ponowne_poznanie_niczego_nie_dziedziczy() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let k = Klucz::losowy();
    let id = osoba(&b, k, "Ola");
    w.ustaw_tryb(id, Tryb::Sam, Some(Path::new("C:\\projekt"))).unwrap();
    w.dodaj_pytanie(&pytanie(id, Kierunek::Od, StanPytania::Kolejka)).unwrap();
    w.wyslij(id, Nr::losowy(), &Tresc::PaczkaCala { paczka: Nr::losowy() }, 1, 2).unwrap();
    w.zuzyj(&k, "claude", 100, 1).unwrap();
    let nowe = osoba(&b, k, "Ola");
    assert_ne!(nowe, id);
    let o = w.osoba(nowe).unwrap().unwrap();
    assert_eq!((o.tryb, o.folder, o.zgoda, o.seria), (Tryb::Ja, None, 1, 0));
    assert_eq!(w.osoby().unwrap().len(), 1);
    assert!(w.pytania_w_stanie(Kierunek::Od, StanPytania::WSZYSTKIE).unwrap().is_empty());
    assert_eq!(w.najblizsze_wygasniecie().unwrap(), None);
    assert_eq!(w.zuzyte(Some(&k), "claude", 0, 100).unwrap().0, 1, "usunięcie osoby nie zeruje jej limitu");
}

#[test]
fn starszy_punkt_nie_wchodzi() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let k = Klucz::losowy();
    let id = osoba(&b, k, "Ola");
    let p = |wersja| PunktZnany { punkt: Klucz::losowy(), wersja };
    let (stary, nowy) = (p(2), p(4));
    w.ustaw_adres(&k, Some(stary), Some(stary), None).unwrap();
    assert_ne!(w.osoba(id).unwrap().unwrap().dom, stary);
    w.ustaw_adres(&k, Some(nowy), Some(nowy), Some("https://p")).unwrap();
    let o = w.osoba(id).unwrap().unwrap();
    assert_eq!((o.dom, o.drzwi, o.przekaznik.as_deref()), (nowy, nowy, Some("https://p")));
}

#[test]
fn seria_i_limity() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let k = Klucz::losowy();
    let id = osoba(&b, k, "Ola");
    assert_eq!([w.policz_list(id, true, Some(7)), w.policz_list(id, false, None), w.policz_list(id, false, None)].map(Result::unwrap), [1, 2, 3]);
    assert_eq!(w.osoba(id).unwrap().unwrap().ostatni_moj, 7);
    assert_eq!(w.policz_list(id, true, None).unwrap(), 1);
    for t in [10, 20, 30] {
        w.zuzyj(&k, "claude", t, 1).unwrap();
        w.zuzyj(&Klucz::losowy(), "claude", t, 1).unwrap();
        w.zuzyj(&k, "pliki", t, 1 << 40).unwrap();
    }
    assert_eq!(w.zuzyte(Some(&k), "claude", 10, 100).unwrap(), (2, 2));
    assert_eq!(w.zuzyte(None, "claude", 0, 100).unwrap().0, 6);
    assert_eq!(w.zuzyte(Some(&k), "pliki", 0, 100).unwrap().1, 3 << 40);
    assert_eq!(w.zuzyte(Some(&k), "claude", 0, 25).unwrap().0, 2, "wpis z przyszłości nie zajmuje limitu");
}

#[test]
fn odebrane_pliki_licza_sie_od_przyjscia() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let osoba = osoba(&b, Klucz::losowy(), "Ola");
    let dodaj = |kierunek, stan| {
        let co = Paczka { nr: Nr::losowy(), nazwa: "a".into(), plikow: 1, bajty: 1, do_pytania: None };
        w.dodaj_paczke(&PaczkaWBazie { co: co.clone(), osoba, kierunek, stan, kiedy: 10, sciezki: vec![], sesja: None }).unwrap();
        co.nr
    };
    dodaj(Kierunek::Do, StanPaczki::Gotowa);
    dodaj(Kierunek::Od, StanPaczki::Odrzucona);
    let nr = dodaj(Kierunek::Od, StanPaczki::Leci);
    assert!(!w.przyszly_pliki(0, 1000).unwrap(), "wysłane, odrzucone i niecałe się nie liczą");
    // Człowiek zgodził się dopiero po kilku dniach
    w.sciezki_paczki(&nr, &["C:\\a".into()], 500).unwrap();
    w.stan_paczki(&nr, StanPaczki::Gotowa).unwrap();
    assert!(w.przyszly_pliki(499, 1000).unwrap() && !w.przyszly_pliki(500, 1000).unwrap());
    assert!(w.przyszly_pliki(0, 500).unwrap() && !w.przyszly_pliki(0, 499).unwrap(), "data z przyszłości się nie liczy");
}

#[test]
fn wiesci_o_pytaniu_znikaja_same() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let (ola, bartek) = (osoba(&b, Klucz::losowy(), "Ola"), osoba(&b, Klucz::losowy(), "Bartek"));
    let na = Nr::losowy();
    let postep = |na, stan| Tresc::Postep { na, stan };
    let zostaja = [postep(Nr::losowy(), UOdbiorcy::CzytaClaude), Tresc::Odmowa { na, powod: Odmowa::Odrzucone }];
    for t in [postep(na, UOdbiorcy::CzekaNaZgode), zostaja[0].clone(), postep(na, UOdbiorcy::CzytaClaude), zostaja[1].clone()] {
        w.wyslij(ola, Nr::losowy(), &t, 1, 2).unwrap();
    }
    w.wyslij(bartek, Nr::losowy(), &postep(na, UOdbiorcy::Sprawdz), 1, 2).unwrap();
    w.usun_postep(ola, &na).unwrap();
    let czeka = |o| w.wychodzace(o).unwrap().into_iter().map(|l| l.tresc).collect::<Vec<_>>();
    assert_eq!(czeka(ola), zostaja);
    assert_eq!(czeka(bartek).len(), 1, "to samo pytanie innej osoby");
}

#[test]
fn skrzynka_liczy_bajty_a_nie_litery() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let id = osoba(&b, Klucz::losowy(), "Ola");
    let p = pytanie(id, Kierunek::Od, StanPytania::Czlowiek);
    let nazwy = serde_json::to_string(&p.zalaczniki).unwrap();
    w.dodaj_pytanie(&p).unwrap();
    w.dodaj_pytanie(&pytanie(id, Kierunek::Od, StanPytania::Koniec)).unwrap();
    assert_eq!(w.skrzynka(id).unwrap(), (1, ("ćma".len() + nazwy.len()) as u64));
}

#[test]
fn dluga_historia_nie_zwalnia_nowych_listow() {
    let mut b = Baza::w_pamieci().unwrap();
    let id = osoba(&b, Klucz::losowy(), "Ola");
    b.zapisz(|w| {
        for i in 0..20_000 {
            let k = if i % 2 == 0 { Kierunek::Od } else { Kierunek::Do };
            w.dodaj_pytanie(&Pytanie { sesja: Some(format!("s{}", i % 100)), ..pytanie(id, k, StanPytania::Koniec) })?;
        }
        w.dodaj_pytanie(&Pytanie { sesja: Some("s7".into()), ..pytanie(id, Kierunek::Od, StanPytania::Rozmowa) })
    })
    .unwrap();
    let w = b.widok();
    let start = std::time::Instant::now();
    for _ in 0..100 {
        assert_eq!(w.skrzynka(id).unwrap().0, 1);
        assert_eq!(w.otwarte_rozmowy("s7").unwrap().len(), 1);
    }
    let trwalo = start.elapsed();
    assert!(trwalo < std::time::Duration::from_millis(300), "sto razy trwa {trwalo:?}");
    assert_eq!(w.pytania_rozmowy("s7").unwrap().len(), 201);
}

#[test]
fn historia_znika_a_otwarte_zostaje() {
    let b = Baza::w_pamieci().unwrap();
    let w = b.widok();
    let id = osoba(&b, Klucz::losowy(), "Ola");
    w.dodaj_pytanie(&pytanie(id, Kierunek::Od, StanPytania::Koniec)).unwrap();
    w.dodaj_pytanie(&pytanie(id, Kierunek::Od, StanPytania::Oddane)).unwrap();
    assert_eq!(w.skasuj_historie(i64::MAX).unwrap(), 1);
    assert_eq!(w.pytania_w_stanie(Kierunek::Od, StanPytania::WSZYSTKIE).unwrap().len(), 1);
}

#[test]
fn plik_na_dysku_ma_trwaly_zapis_i_nie_otworzy_go_starszy_program() {
    let f = std::env::temp_dir().join(format!("przesmyk-baza-{}", Nr::losowy()));
    let plik = f.join("a").join("przesmyk.db");
    {
        let mut b = Baza::otworz(&plik).unwrap();
        let s: i64 = b.widok().query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
        assert_eq!(s, 2, "FULL");
        b.zapisz(|w| w.ustaw("x", &1)).unwrap();
    }
    let b = Baza::otworz(&plik).unwrap();
    assert_eq!(b.widok().ustawienie::<i32>("x").unwrap(), Some(1));
    b.widok().pragma_update(None, "user_version", 99).unwrap();
    drop(b);
    assert!(Baza::otworz(&plik).is_err());
    std::fs::remove_dir_all(f).unwrap();
}
