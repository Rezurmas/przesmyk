//! Składa cały stan okna z bazy i z pamięci.

use anyhow::Result;
use baza::{Osoba, PaczkaWBazie, SprawaWBazie, StanPaczki, StanPytania, Widok};
use wspolne::{
    okno::{
        CoIdzie, Czlowiek, Dokad, Droga, Kierunek, Lacznosc, Sprawa, StanDrogi, StanOkna, Tryb, TypSprawy, WDrodze, Wtyczka, ZalacznikSprawy,
    },
    protokol::{DecyzjaPaczki, Tresc},
    styki::StanLacza,
};

use crate::{
    KonfigSilnika,
    pamiec::{Pamiec, nazwa_folderu},
    teksty,
};

pub fn stan(w: &Widok, pam: &Pamiec, k: &KonfigSilnika, numer: u64) -> Result<StanOkna> {
    let osoby = w.osoby()?;
    let pauza = w.ustawienie("pauza")?.unwrap_or(false);
    let dokad = match w.ustawienie("dokad")?.unwrap_or_default() {
        Dokad::Rozmowa { id } if !pam.otwarta(&id) => Dokad::Ostatnia,
        d => d,
    };
    let paczki = w.otwarte_paczki()?;
    let mut czeka: Vec<Sprawa> = pam
        .pukania
        .iter()
        .rev()
        .filter(|p| !p.odprawione)
        .filter_map(|p| {
            let (_, kod) = p.kto.as_ref()?;
            Some(Sprawa {
                id: p.id,
                typ: TypSprawy::Pukanie,
                osoba: None,
                imie: String::new(),
                kod: kod.clone(),
                kiedy: p.kiedy,
                tekst: "Ktoś nowy puka i chce się z Tobą połączyć.".into(),
                pod: Some("Otwórz tylko komuś, z kim właśnie rozmawiasz.".into()),
                rozmowa: None,
                zalaczniki: vec![],
                gotowa: true,
            })
        })
        .collect();
    for s in w.sprawy()? {
        if let Some(o) = osoby.iter().find(|o| o.id == s.osoba) {
            czeka.push(sprawa(w, pam, &dokad, s, o)?);
        }
    }
    let ludzie = osoby.iter().map(|o| czlowiek(w, pam, o, pauza, &paczki)).collect::<Result<_>>()?;
    // Od najważniejszego
    let klopot = ["dysk", "zapora", "claude", "wtyczka"].iter().find_map(|id| pam.klopoty.get(*id));
    Ok(StanOkna {
        numer,
        program: k.wersja.clone(),
        moj_kod: k.kod.to_string(),
        siec: pam.internet,
        pauza,
        nowi: w.ustawienie("nowi")?.unwrap_or(true),
        wtyczka: pam.wtyczka.unwrap_or(Wtyczka::Trwa),
        autostart: w.ustawienie("autostart")?.unwrap_or(false),
        rozmowy: pam.otwarte(),
        dokad,
        ludzie,
        czeka,
        laczenie: pam.spotkanie.as_ref().map(|s| s.laczenie.clone()),
        klopot: klopot.cloned(),
        limity: w.ustawienie("limity")?.unwrap_or_default(),
    })
}

fn sprawa(w: &Widok, pam: &Pamiec, dokad: &Dokad, s: SprawaWBazie, o: &Osoba) -> Result<Sprawa> {
    let pytanie = match s.typ {
        TypSprawy::Pytanie | TypSprawy::Sprawdz => w.pytanie(Kierunek::Od, o.id, &s.nr)?,
        _ => None,
    };
    let mut zalaczniki = vec![];
    for z in pytanie.iter().flat_map(|p| &p.zalaczniki) {
        let jest = w.paczka(&z.paczka)?.is_some_and(|p| p.stan == StanPaczki::Gotowa);
        zalaczniki.push(ZalacznikSprawy { nazwa: z.nazwa.clone(), bajty: z.bajty, jest });
    }
    // Do otwartej rozmowy trafia pytanie w zwykłym trybie i odpowiedź, której rozmowy już nie ma
    let do_rozmowy = match s.typ {
        TypSprawy::Pytanie | TypSprawy::Sprawdz => o.tryb == Tryb::Ja || o.folder.is_none(),
        TypSprawy::Odpowiedz => true,
        _ => false,
    };
    let pytala = || -> Result<Option<String>> {
        Ok(if s.typ == TypSprawy::Odpowiedz { w.pytanie(Kierunek::Do, o.id, &s.nr)?.and_then(|p| p.sesja) } else { None })
    };
    let rozmowa = if do_rozmowy {
        let wybrana = pytala()?.filter(|r| pam.otwarta(r)).or_else(|| s.rozmowa.clone().filter(|r| pam.otwarta(r)));
        wybrana.or_else(|| pam.domyslna_rozmowa(dokad))
    } else {
        None
    };
    Ok(Sprawa {
        id: s.id,
        typ: s.typ,
        osoba: Some(o.id),
        imie: o.imie.clone(),
        kod: o.kod.clone(),
        kiedy: s.kiedy,
        tekst: s.tekst,
        pod: s.pod,
        rozmowa,
        zalaczniki,
        gotowa: pytanie.is_none_or(|p| p.stan != StanPytania::Zalaczniki),
    })
}

fn czlowiek(w: &Widok, pam: &Pamiec, o: &Osoba, pauza: bool, paczki: &[PaczkaWBazie]) -> Result<Czlowiek> {
    let lacze = pam.lacza.get(&o.klucz);
    let lacznosc = match lacze {
        _ if pauza || o.stop => Lacznosc::Wstrzymano,
        Some(StanLacza::Polaczono { .. }) => Lacznosc::Polaczono,
        _ => Lacznosc::Poza,
    };
    let moje = || paczki.iter().filter(|p| p.osoba == o.id);
    let droga = match lacze {
        Some(StanLacza::Polaczono { wprost, ms, .. }) if lacznosc == Lacznosc::Polaczono => Some(Droga {
            wprost: *wprost,
            ms: *ms,
            mb_s: moje().filter(|p| p.kierunek == Kierunek::Do).find_map(|p| pam.paczki.get(&p.co.nr)?.mb_s),
            rada: (!wprost).then(|| {
                let przeszkoda = |kto| pam.przeszkody.get(&kto).copied();
                teksty::rada(przeszkoda(None), przeszkoda(Some(o.klucz)), pam.zapora).into()
            }),
        }),
        _ => None,
    };
    let pelna = pam.wysylanie.get(&o.id).is_some_and(|x| x.pelna_skrzynka);
    let mut kolejka = vec![];
    for l in w.wychodzace(o.id)? {
        let (Tresc::Pytanie { tekst, .. } | Tresc::Odpowiedz { tekst, .. }) = &l.tresc else { continue };
        kolejka.push(WDrodze {
            nr: l.nr,
            co: CoIdzie::List,
            kierunek: Kierunek::Do,
            nazwa: String::new(),
            bajty: tekst.len() as u64,
            zrobione: 0,
            mb_s: None,
            zostalo_s: None,
            stan: match lacznosc {
                Lacznosc::Polaczono if pelna => StanDrogi::BrakMiejsca,
                Lacznosc::Polaczono => StanDrogi::Leci,
                _ => StanDrogi::CzekaNaOsobe,
            },
            kiedy: l.utworzony,
        });
    }
    // Paczka, o której decydujesz Ty, jest już w „Czeka na Ciebie”
    for p in moje().filter(|p| !matches!(p.stan, StanPaczki::Pyta | StanPaczki::Zgoda)) {
        let lot = pam.paczki.get(&p.co.nr);
        kolejka.push(WDrodze {
            nr: p.co.nr,
            co: CoIdzie::Plik,
            kierunek: p.kierunek,
            nazwa: p.co.nazwa.clone(),
            bajty: p.co.bajty,
            zrobione: lot.map_or(0, |x| x.zrobione.min(p.co.bajty)),
            mb_s: lot.and_then(|x| x.mb_s),
            zostalo_s: lot.and_then(|x| x.zostalo_s),
            stan: stan_paczki(w, pam, p, o, pauza)?,
            kiedy: p.kiedy,
        });
    }
    kolejka.sort_by_key(|x| x.kiedy);
    Ok(Czlowiek {
        id: o.id,
        imie: o.imie.clone(),
        kod: o.kod.clone(),
        lacznosc,
        stop: o.stop,
        tryb: o.tryb,
        folder: o.folder.as_deref().map(nazwa_folderu),
        czyta: o.czyta,
        wpuszcza: o.wpuszcza,
        strona: o.strona,
        kolejka,
        droga,
        limit_mbit: o.limit_mbit,
        klopot: pam.klopoty.values().find(|k| k.osoba == Some(o.id)).cloned(),
    })
}

pub fn stan_paczki(_w: &Widok, pam: &Pamiec, p: &PaczkaWBazie, o: &Osoba, pauza: bool) -> Result<StanDrogi> {
    let polaczony = !pauza && !o.stop && pam.polaczony(&o.klucz);
    Ok(match p.stan {
        StanPaczki::Spis => StanDrogi::Sprawdza,
        StanPaczki::Zgoda | StanPaczki::Pyta => StanDrogi::CzekaNaZgode,
        StanPaczki::Kolejka => StanDrogi::WKolejce,
        _ if !polaczony => StanDrogi::CzekaNaOsobe,
        StanPaczki::Zapowiedziana => match pam.decyzje.get(&p.co.nr).map(|(_, d)| d) {
            Some(DecyzjaPaczki::CzekaNaZgode) => StanDrogi::CzekaNaZgode,
            Some(DecyzjaPaczki::BrakMiejsca) => StanDrogi::BrakMiejsca,
            _ => StanDrogi::WKolejce,
        },
        _ if !pam.wprost(&o.klucz) => StanDrogi::CzekaNaDroge,
        _ if pam.paczki.get(&p.co.nr).is_some_and(|x| x.sprawdza) => StanDrogi::Sprawdza,
        _ => StanDrogi::Leci,
    })
}

pub fn opis_drogi(s: StanDrogi) -> &'static str {
    match s {
        StanDrogi::CzekaNaOsobe => "czeka, aż druga osoba będzie w zasięgu",
        StanDrogi::CzekaNaDroge => "czeka na bezpośrednie połączenie",
        StanDrogi::CzekaNaZgode => "czeka na zgodę",
        StanDrogi::WKolejce => "w kolejce",
        StanDrogi::Leci => "w drodze",
        StanDrogi::Sprawdza => "sprawdzanie",
        StanDrogi::BrakMiejsca => "u drugiej osoby brakuje miejsca",
    }
}
