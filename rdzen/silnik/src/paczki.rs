//! Paczki plików: kto może przysłać, ile, kiedy i co dalej, gdy coś pójdzie nie tak. Same dane przenosi skrzynia `pliki`.

use std::{path::{Path, PathBuf}, sync::Arc};

use anyhow::Result;
use baza::{Osoba, PaczkaWBazie, StanPaczki, StanPytania, WynikPytania};
use wspolne::{
    DOBA_MS, Klucz, Nr,
    okno::{Kierunek, Klopot, Ruch, TypSprawy, Wynik, nazwa_pliku},
    protokol::{DecyzjaPaczki, Paczka, Tresc},
    styki::{BladPlikow, Spisane, ZdarzeniePlikow},
};

use crate::{
    DoSystemu,
    kontekst::{Kontekst, TrescSprawy},
    pamiec::{WLocie, nazwa_folderu},
    skutek::{Budzik, Skutek},
    sprawy::info,
    teksty,
    watek::{Watek, Zdarzenie},
};

/// Tyle od jednej osoby wchodzi na dobę bez pytania, liczone po rozpakowaniu.
const BEZ_PYTANIA: u64 = 5_000_000_000;
/// Najmniej tyle bierze z dobowej granicy każdy plik, także pusty, bo tyle zajmuje na dysku razem ze swoim wpisem.
const WAGA_PLIKU: u64 = 5120;
/// Tyle przesyłek od jednej osoby idzie naraz, reszta czeka.
const NARAZ: usize = 3;
const MAX_PLIKOW: u64 = 200_000;

/// Tyle paczka bierze z dobowej granicy. Same foldery też coś zajmują.
fn waga(p: &Paczka) -> u64 {
    p.bajty.max(p.plikow.max(1).saturating_mul(WAGA_PLIKU))
}

impl Kontekst<'_> {
    // ------------------------------------------------------------ wysyłanie

    /// Zapisuje paczkę i zleca spis. Zanim spis będzie gotowy, nikt po drugiej stronie o niej nie wie.
    pub fn nowa_paczka(&mut self, osoba: i64, zrodla: Vec<PathBuf>, pytanie: Option<Nr>, sesja: Option<String>) -> Result<Nr> {
        let nr = Nr::losowy();
        let nazwa = zrodla.first().map(|p| nazwa_folderu(p)).unwrap_or_default();
        self.w.dodaj_paczke(&PaczkaWBazie {
            co: Paczka { nr, nazwa, plikow: 0, bajty: 0, do_pytania: pytanie },
            osoba,
            kierunek: Kierunek::Do,
            stan: StanPaczki::Spis,
            kiedy: self.teraz,
            sciezki: zrodla.clone(),
            sesja,
        })?;
        self.zrob(Skutek::Spisz { nr, zrodla });
        Ok(nr)
    }

    /// Człowiek wybrał pliki w systemowym oknie, więc żadna dalsza zgoda nie jest potrzebna.
    pub fn wybrano_pliki(&mut self, osoba: i64, sciezki: Vec<PathBuf>) -> Result<Wynik> {
        let Some(o) = self.w.osoba(osoba)? else { return Ok(nieaktualne()) };
        if sciezki.is_empty() {
            return Ok(Wynik::default());
        }
        self.kliknal(&o)?;
        self.nowa_paczka(o.id, sciezki, None, None)?;
        Ok(Wynik::default())
    }

    pub fn spisane(&mut self, nr: Nr, wynik: Result<Spisane, BladPlikow>) -> Result<()> {
        let Some(p) = self.w.paczka(&nr)?.filter(|p| p.kierunek == Kierunek::Do && p.stan == StanPaczki::Spis) else {
            self.zrob(Skutek::PorzucPaczke(nr)); // wycofana w trakcie spisywania
            return Ok(());
        };
        let s = match wynik {
            Ok(s) => s,
            Err(e) => return self.paczka_przepadla(&nr, StanPaczki::Wycofana, &zdanie(&e)),
        };
        self.w.spis_paczki(&nr, &s.nazwa, s.plikow, s.bajty)?;
        self.w.stan_paczki_bez_spraw(&nr, StanPaczki::Zgoda)?;
        // Otwarta sprawa „Wyślij” znaczy, że człowiek jeszcze się nie zgodził
        let zgoda = self.w.sprawa_o(TypSprawy::Wyslac, p.osoba, &nr)?;
        if let Some(pytanie) = p.co.do_pytania {
            if let Some(q) = self.w.pytanie(Kierunek::Do, p.osoba, &pytanie)? {
                self.sprobuj_wypuscic(q.id)?;
            }
        } else if let Some(stara) = zgoda {
            let t = TrescSprawy { tekst: teksty::paczka(&s.nazwa, s.plikow, s.bajty), pod: stara.pod, ..Default::default() };
            self.nowa_sprawa(TypSprawy::Wyslac, p.osoba, nr, t)?;
        } else if let Some(p) = self.w.paczka(&nr)? {
            self.zapowiedz(&p)?;
        }
        Ok(())
    }

    /// Mówi drugiej osobie, że mamy dla niej paczkę. List ma ten sam numer co paczka, więc wycofanie obejmuje oboje.
    pub fn zapowiedz(&mut self, p: &PaczkaWBazie) -> Result<()> {
        self.w.stan_paczki(&p.co.nr, StanPaczki::Zapowiedziana)?;
        self.wyslij(p.osoba, p.co.nr, &Tresc::Paczka(p.co.clone()))?;
        Ok(())
    }

    pub fn przyszla_decyzja(&mut self, o: &Osoba, nr: &Nr, kolejny: u64, d: DecyzjaPaczki) -> Result<()> {
        // Listy mogą się wyprzedzić, a liczy się ostatnie słowo
        if self.pam.decyzje.get(nr).is_some_and(|(k, _)| *k > kolejny) {
            return Ok(());
        }
        let nasza = |p: &PaczkaWBazie| p.osoba == o.id && p.kierunek == Kierunek::Do;
        let Some(p) =
            self.w.paczka(nr)?.filter(|p| nasza(p) && matches!(p.stan, StanPaczki::Zapowiedziana | StanPaczki::Leci))
        else {
            return Ok(());
        };
        match d {
            DecyzjaPaczki::Przyjeta => {
                self.w.stan_paczki(nr, StanPaczki::Leci)?;
                self.zrob(Skutek::WyslijPaczke { nr: *nr, komu: o.klucz });
            }
            DecyzjaPaczki::Odrzucona => return self.paczka_przepadla(nr, StanPaczki::Odrzucona, "Druga osoba tego nie przyjęła."),
            DecyzjaPaczki::ZlySpis => {
                return self.paczka_przepadla(nr, StanPaczki::Odrzucona, "Ma za dużo plików, inną zawartość niż w zapowiedzi albo nazwy, których nie da się zapisać.");
            }
            DecyzjaPaczki::CzekaNaZgode | DecyzjaPaczki::WKolejce | DecyzjaPaczki::BrakMiejsca | DecyzjaPaczki::Inna => {
                if p.stan == StanPaczki::Leci {
                    self.w.stan_paczki(nr, StanPaczki::Zapowiedziana)?;
                }
            }
        }
        self.zrob(Skutek::Decyzja(*nr, kolejny, d));
        Ok(())
    }

    /// Odbiorca ma całość. Ta wiadomość wystarczy, nawet gdy padliśmy tuż przed końcem wysyłania.
    /// Liczy się też po naszym wycofaniu: minęło się z ostatnim bajtem, a pliki już tam leżą.
    pub fn paczka_doszla(&mut self, o: &Osoba, nr: &Nr) -> Result<()> {
        if let Some(p) = self.w.paczka(nr)?.filter(|p| p.osoba == o.id && p.kierunek == Kierunek::Do && (p.stan.otwarta() || p.stan == StanPaczki::Wycofana)) {
            self.zamknij_paczke(nr, StanPaczki::Gotowa)?;
            self.zrob(Skutek::Ruch(ruch_pliku(&p, o, 1.0, None)));
            self.predkosc(o); // koniec „pełnej prędkości”, była tylko dla tego pliku
        }
        Ok(())
    }

    /// Nasza paczka nie dojdzie. Załącznik pyta, co z pytaniem, a zwykły plik mówi o tym jednym zdaniem w oknie.
    pub fn paczka_przepadla(&mut self, nr: &Nr, stan: StanPaczki, dlaczego: &str) -> Result<()> {
        let Some(p) = self.w.paczka(nr)?.filter(|p| p.stan.otwarta()) else { return Ok(()) };
        let zapowiedziana = matches!(p.stan, StanPaczki::Zapowiedziana | StanPaczki::Leci);
        self.zamknij_paczke(nr, stan)?;
        let nazwa = teksty::skroc(&p.co.nazwa, 60);
        let zdanie = format!("„{nazwa}”: {}", male(dlaczego));
        let pytanie = match p.co.do_pytania {
            Some(n) => self.w.pytanie(Kierunek::Do, p.osoba, &n)?,
            None => None,
        };
        // Gdy pytanie już wyszło, odbiorca dowie się o braku pliku dopiero po decyzji człowieka. Inaczej jego Claude ruszyłby bez pliku.
        let czeka_na_decyzje = pytanie.as_ref().is_some_and(|q| matches!(q.stan, StanPytania::Wychodzi | StanPytania::Dotarlo));
        if zapowiedziana && stan == StanPaczki::Wycofana && !czeka_na_decyzje {
            self.wyslij(p.osoba, Nr::losowy(), &Tresc::Wycofane { ktore: vec![*nr], wygasly: false })?;
        }
        match pytanie {
            // Jeszcze nie wyszło: Claude od razu dowiaduje się, który plik zawinił, i może spróbować inaczej
            Some(q) if q.stan == StanPytania::Wstrzymane => {
                self.zakoncz_nasze(&q, WynikPytania::Niewyslane, Some(&zdanie))?;
            }
            Some(q) if matches!(q.stan, StanPytania::Wychodzi | StanPytania::Dotarlo) => {
                let t = TrescSprawy { tekst: q.tekst.clone(), pod: Some(zdanie), ..Default::default() };
                let id = self.nowa_sprawa(TypSprawy::BezPliku, p.osoba, q.nr, t)?;
                self.zrob(Skutek::Sprawa(id));
            }
            Some(_) => {}
            None => {
                let tekst = format!("„{nazwa}” nie dotrze do: {}. {dlaczego}", self.osoba(p.osoba)?.imie);
                self.zrob(Skutek::Klopot(Klopot::do_zamkniecia(format!("plik {nr}"), Some(p.osoba), tekst)));
            }
        }
        Ok(())
    }

    /// Druga osoba zgodziła się na mniej, niż paczka ma teraz, więc zapowiadamy ją od nowa, pod nowym numerem.
    /// Załącznik należy do pytania, które już wyszło, więc o nim decyduje człowiek.
    fn od_nowa(&mut self, nr: &Nr) -> Result<Option<Nr>> {
        let Some(p) = self.w.paczka(nr)?.filter(|p| p.stan == StanPaczki::Leci) else { return Ok(None) };
        if p.co.do_pytania.is_some() {
            self.paczka_przepadla(nr, StanPaczki::Wycofana, &zdanie(&BladPlikow::Wieksza))?;
            return Ok(None);
        }
        self.zamknij_paczke(nr, StanPaczki::Wycofana)?;
        self.wyslij(p.osoba, Nr::losowy(), &Tresc::Wycofane { ktore: vec![*nr], wygasly: false })?;
        self.nowa_paczka(p.osoba, p.sciezki, None, p.sesja).map(Some)
    }

    /// Paczka dalej nie idzie, więc jej zapowiedź i wszystko, co o niej pamięta moduł plików, też nie są już potrzebne.
    pub fn zamknij_paczke(&mut self, nr: &Nr, stan: StanPaczki) -> Result<()> {
        self.w.stan_paczki(nr, stan)?;
        self.w.usun_wychodzacy(nr)?;
        self.zrob(Skutek::PorzucPaczke(*nr));
        Ok(())
    }

    /// Kończy wszystkie niedokończone paczki pytania i mówi, które to były.
    pub fn zamknij_paczki(&mut self, pytanie: &Nr, k: Kierunek, stan: StanPaczki) -> Result<Vec<Nr>> {
        let mut zamkniete = vec![];
        for p in self.w.paczki_pytania(pytanie)?.into_iter().filter(|p| p.kierunek == k && p.stan.otwarta()) {
            self.zamknij_paczke(&p.co.nr, stan)?;
            zamkniete.push(p.co.nr);
        }
        Ok(zamkniete)
    }

    // ------------------------------------------------------------ odbieranie

    pub fn przyszla_paczka(&mut self, o: &Osoba, co: Paczka) -> Result<()> {
        if self.w.paczka(&co.nr)?.is_some() {
            return Ok(()); // cudzy numer, który już mamy, niczego nie zmienia
        }
        let co = Paczka { nazwa: nazwa_pliku(&co.nazwa), ..co };
        let nr = co.nr;
        let zly = co.plikow > MAX_PLIKOW || co.plikow == 0 && co.bajty > 0;
        let p = PaczkaWBazie {
            co,
            osoba: o.id,
            kierunek: Kierunek::Od,
            stan: if zly { StanPaczki::Odrzucona } else { StanPaczki::Kolejka },
            kiedy: self.teraz,
            sciezki: vec![],
            sesja: None,
        };
        self.w.dodaj_paczke(&p)?;
        if zly {
            return self.zdecyduj(o.id, nr, DecyzjaPaczki::ZlySpis);
        }
        if let Some(q) = p.co.do_pytania {
            // Załącznik pytania, które już się skończyło, nie ma po co przychodzić
            if self.w.pytanie(Kierunek::Od, o.id, &q)?.is_some_and(|q| q.stan == StanPytania::Koniec) {
                self.w.stan_paczki(&nr, StanPaczki::Odrzucona)?;
                return self.zdecyduj(o.id, nr, DecyzjaPaczki::Odrzucona);
            }
        }
        self.rusz_kolejke(o)?;
        if self.w.paczka(&nr)?.is_some_and(|x| x.stan == StanPaczki::Kolejka) {
            self.zdecyduj(o.id, nr, DecyzjaPaczki::WKolejce)?;
        }
        Ok(())
    }

    /// Decyzje, których ta osoba jeszcze nie odebrała.
    fn decyzje_w_kolejce(&self, osoba: i64) -> Result<impl Iterator<Item = (Nr, Nr)>> {
        let listy = self.w.wychodzace(osoba)?.into_iter();
        Ok(listy.filter_map(|l| if let Tresc::DecyzjaPaczki { paczka, .. } = l.tresc { Some((l.nr, paczka)) } else { None }))
    }

    /// Kto nie odbiera decyzji, nie może przysyłać następnych paczek bez końca. Jego list poczeka i wejdzie, gdy tamte wyjdą.
    pub fn za_duzo_decyzji(&self, osoba: i64, granica: usize) -> Result<bool> {
        Ok(self.decyzje_w_kolejce(osoba)?.count() >= granica)
    }

    /// O jednej paczce czeka tylko ostatnie słowo.
    pub fn zdecyduj(&mut self, osoba: i64, nr: Nr, decyzja: DecyzjaPaczki) -> Result<()> {
        for (list, _) in self.decyzje_w_kolejce(osoba)?.filter(|(_, paczka)| *paczka == nr) {
            self.w.usun_wychodzacy(&list)?;
        }
        self.wyslij(osoba, Nr::losowy(), &Tresc::DecyzjaPaczki { paczka: nr, decyzja })?;
        Ok(())
    }

    /// Wpuszcza następne paczki z kolejki, dopóki jest wolne miejsce.
    pub fn rusz_kolejke(&mut self, o: &Osoba) -> Result<()> {
        let paczki: Vec<_> = self.w.otwarte_paczki()?.into_iter().filter(|p| p.osoba == o.id && p.kierunek == Kierunek::Od).collect();
        let mut leci = paczki.iter().filter(|p| p.stan == StanPaczki::Leci).count();
        for p in paczki.into_iter().filter(|p| p.stan == StanPaczki::Kolejka) {
            let (_, dzis) = self.w.zuzyte(Some(&o.klucz), "pliki", self.teraz - DOBA_MS, self.teraz)?;
            let sama = o.wpuszcza && dzis.saturating_add(waga(&p.co)) <= BEZ_PYTANIA;
            if !sama {
                self.zapytaj_o_paczke(&p, None)?;
                self.zdecyduj(p.osoba, p.co.nr, DecyzjaPaczki::CzekaNaZgode)?;
            } else if leci < NARAZ {
                leci += 1;
                self.w.zuzyj(&o.klucz, "pliki", self.teraz, waga(&p.co))?;
                self.wpusc(&p, o)?;
            }
        }
        Ok(())
    }

    fn zapytaj_o_paczke(&mut self, p: &PaczkaWBazie, klopot: Option<&str>) -> Result<()> {
        self.w.stan_paczki(&p.co.nr, StanPaczki::Pyta)?;
        let t = TrescSprawy {
            tekst: teksty::paczka(&p.co.nazwa, p.co.plikow, p.co.bajty),
            pod: klopot.map(str::to_owned).or_else(|| p.co.do_pytania.map(|_| "Załącznik do pytania.".to_owned())),
            ..Default::default()
        };
        let id = self.nowa_sprawa(TypSprawy::Plik, p.osoba, p.co.nr, t)?;
        self.zrob(Skutek::Sprawa(id));
        Ok(())
    }

    pub fn wpusc(&mut self, p: &PaczkaWBazie, o: &Osoba) -> Result<()> {
        self.w.stan_paczki(&p.co.nr, StanPaczki::Leci)?;
        self.zrob(Skutek::Przyjmij { od: o.klucz, co: p.co.clone(), cel: self.folder_osoby(o) });
        Ok(())
    }

    pub fn folder_osoby(&self, o: &Osoba) -> PathBuf {
        self.k.pobrane.join(nazwa_pliku(&o.imie))
    }

    /// Człowiek nie chce tej paczki. O załączniku nadawca zdecyduje sam: pytanie bez pliku albo wycofanie.
    pub fn odrzuc_paczke(&mut self, p: &PaczkaWBazie) -> Result<()> {
        self.w.stan_paczki(&p.co.nr, StanPaczki::Odrzucona)?;
        self.zrob(Skutek::PorzucPaczke(p.co.nr));
        self.zdecyduj(p.osoba, p.co.nr, DecyzjaPaczki::Odrzucona)?;
        let o = self.osoba(p.osoba)?;
        self.rusz_kolejke(&o)
    }

    /// Miejsce jest zarezerwowane albo wiadomo, czemu się nie da.
    pub fn przyjeta(&mut self, nr: Nr, wynik: Result<(), BladPlikow>) -> Result<()> {
        let Some(p) = self.odbierana(&nr)? else {
            self.zrob(Skutek::PorzucPaczke(nr));
            return Ok(());
        };
        match wynik {
            Ok(()) => self.zdecyduj(p.osoba, nr, DecyzjaPaczki::Przyjeta),
            Err(e) => self.nie_da_sie(&p, &e),
        }
    }

    fn odbierana(&self, nr: &Nr) -> Result<Option<PaczkaWBazie>> {
        Ok(self.w.paczka(nr)?.filter(|p| p.kierunek == Kierunek::Od && p.stan == StanPaczki::Leci))
    }

    /// Nie możemy przyjąć paczki, na którą była zgoda. Gdy człowiek może coś z tym zrobić, decyzja wraca do niego.
    fn nie_da_sie(&mut self, p: &PaczkaWBazie, e: &BladPlikow) -> Result<()> {
        self.zrob(Skutek::PorzucPaczke(p.co.nr));
        if matches!(e, BladPlikow::ZlySpis | BladPlikow::ZaDuzo) {
            self.w.stan_paczki(&p.co.nr, StanPaczki::Odrzucona)?;
            self.zdecyduj(p.osoba, p.co.nr, DecyzjaPaczki::ZlySpis)?;
        } else {
            self.zapytaj_o_paczke(p, Some(&zdanie(e)))?;
            // Innego kłopotu nadawca nie zrozumie, a decyzja i tak wróciła do człowieka
            let d = if *e == BladPlikow::BrakMiejsca { DecyzjaPaczki::BrakMiejsca } else { DecyzjaPaczki::CzekaNaZgode };
            self.zdecyduj(p.osoba, p.co.nr, d)?;
        }
        let o = self.osoba(p.osoba)?;
        self.rusz_kolejke(&o)
    }

    fn odebrana(&mut self, nr: &Nr, gdzie: &[PathBuf]) -> Result<()> {
        // Skończona wcześniej, a nadawca pyta jeszcze raz: potwierdzenie mogło przepaść razem z programem.
        // Wycofana też się liczy: pliki mają już swoje nazwy, więc wycofanie się spóźniło i nadawca ma o tym wiedzieć.
        let Some(p) = self.w.paczka(nr)?.filter(|p| p.kierunek == Kierunek::Od) else { return Ok(()) };
        if p.stan != StanPaczki::Gotowa {
            self.w.sciezki_paczki(nr, gdzie, self.teraz)?;
            self.w.stan_paczki(nr, StanPaczki::Gotowa)?;
        }
        self.wyslij(p.osoba, Nr::losowy(), &Tresc::PaczkaCala { paczka: *nr })?;
        if let Some(q) = p.co.do_pytania {
            self.sprawdz_zalaczniki(p.osoba, &q)?;
        }
        let o = self.osoba(p.osoba)?;
        self.rusz_kolejke(&o)
    }
}

pub fn nieaktualne() -> Wynik {
    info("Tej osoby nie ma już na liście.")
}

fn zdanie(e: &BladPlikow) -> String {
    match e {
        BladPlikow::BrakMiejsca => "Na dysku zostałoby mniej niż 10 GB wolnego miejsca.".into(),
        e => {
            let t = e.to_string();
            let mut z = t.chars();
            z.next().map(|c| c.to_uppercase().chain(z).collect::<String>() + ".").unwrap_or_default()
        }
    }
}

/// Zdanie w środku innego zdania zaczyna się małą literą.
fn male(t: &str) -> String {
    let mut z = t.chars();
    z.next().map(|c| c.to_lowercase().chain(z).collect()).unwrap_or_default()
}

// ---------------------------------------------------------------- to, co wymaga pamięci i zadań

impl Watek {
    /// Po restarcie, zanim ruszy sieć: moduł plików musi znów znać każdą paczkę, na którą była zgoda.
    pub(crate) async fn wznow_paczki(&mut self, paczki: Vec<PaczkaWBazie>) {
        let pliki = self.czesci.pliki.clone();
        pliki.posprzataj(paczki.iter().map(|p| p.co.nr).collect()).await;
        for p in paczki {
            let Some((klucz, cel)) = self.transakcja(|k| {
                let o = k.osoba(p.osoba)?;
                Ok((o.klucz, k.folder_osoby(&o)))
            }) else {
                continue;
            };
            match (p.kierunek, p.stan) {
                (Kierunek::Od, StanPaczki::Leci) => {
                    let nr = p.co.nr;
                    // Zamknięcie mogło nastąpić między zapisem zgody a wysłaniem decyzji.
                    let wynik = pliki.przyjmij(klucz, p.co, cel).await;
                    self.transakcja(|k| k.przyjeta(nr, wynik));
                }
                (Kierunek::Do, StanPaczki::Spis) => self.wykonaj(Skutek::Spisz { nr: p.co.nr, zrodla: p.sciezki }),
                _ => {}
            }
        }
    }

    pub(crate) fn wyslij_paczke(&mut self, nr: Nr, komu: Klucz) {
        if !self.pam.wprost(&komu) || self.pam.paczki.get(&nr).is_some_and(|p| p.zadanie.is_some()) {
            return; // ruszy, gdy pojawi się droga wprost
        }
        // Każda paczka zajmuje strumień sterujący. Muszą zostać wolne strumienie na dane.
        self.pam.miejsca_wysylek.retain(|_, m| Arc::strong_count(m) > 1);
        let miejsca = self.pam.miejsca_wysylek.entry(komu).or_insert_with(|| Arc::new(tokio::sync::Semaphore::new(NARAZ))).clone();
        let (pliki, kanal, u) = (self.czesci.pliki.clone(), self.kanal(komu), self.uchwyt.clone());
        let z = self.zadanie(async move {
            let Ok(_miejsce) = miejsca.acquire().await else { return };
            let wynik = pliki.wyslij(nr, kanal).await;
            u.zdarzenie(Zdarzenie::WyslanaPaczka { nr, wynik });
        });
        self.pam.paczki.entry(nr).or_default().zadanie = Some(z);
    }

    /// Folder powstaje z pierwszym plikiem, a pustego nie ma po co pokazywać.
    pub(crate) fn pokaz_odebrane(&mut self, osoba: i64) -> Wynik {
        match self.transakcja(|k| Ok(k.w.osoba(osoba)?.map(|o| k.folder_osoby(&o)))) {
            Some(Some(f)) if f.is_dir() => self.system(DoSystemu::PokazFolder(f)),
            Some(Some(_)) => info("Nic jeszcze nie przyszło."),
            _ => nieaktualne(),
        }
    }

    /// Kolejna próba paczki, która stanęła w drodze.
    pub(crate) fn pchnij_paczke(&mut self, nr: Nr) {
        let w = self.baza.widok();
        let Ok(Some(p)) = w.paczka(&nr) else { return };
        if p.kierunek == Kierunek::Do
            && p.stan == StanPaczki::Leci
            && let Ok(Some(o)) = w.osoba(p.osoba)
            && !o.stop
        {
            self.wyslij_paczke(nr, o.klucz);
        }
    }

    pub(crate) fn pchnij_paczki(&mut self, osoba: i64) {
        let paczki = self.baza.widok().otwarte_paczki().unwrap_or_default();
        for p in paczki.iter().filter(|p| p.osoba == osoba && p.kierunek == Kierunek::Do && p.stan == StanPaczki::Leci) {
            self.pchnij_paczke(p.co.nr);
        }
    }

    pub(crate) fn wyslana_paczka(&mut self, nr: Nr, wynik: Result<(), BladPlikow>) {
        let nieudane = {
            let p = self.pam.paczki.entry(nr).or_default();
            p.zadanie = None;
            p.mb_s = None;
            p.zostalo_s = None;
            p.sprawdza = false;
            if wynik.is_ok() { 0 } else { p.nieudane + 1 }
        };
        match wynik {
            Ok(()) => {
                self.transakcja(|k| {
                    let Some(p) = k.w.paczka(&nr)? else { return Ok(()) };
                    let o = k.osoba(p.osoba)?;
                    k.paczka_doszla(&o, &nr)
                });
            }
            Err(BladPlikow::Droga(_) | BladPlikow::Nieznana) => {
                self.pam.paczki.entry(nr).or_default().nieudane = nieudane;
                let odstepy = &self.konfig.czasy.ponawianie;
                if let Some(ile) = odstepy.get(nieudane as usize - 1).or(odstepy.last()).copied() {
                    self.nastaw(ile, Budzik::Paczka(nr));
                }
            }
            // Tylko raz: plik, który rośnie bez końca, pytałby drugą osobę w kółko
            Err(BladPlikow::Wieksza) if !self.pam.paczki.get(&nr).is_some_and(|p| p.urosla) => {
                if let Some(nowa) = self.transakcja(|k| k.od_nowa(&nr)).flatten() {
                    self.pam.paczki.entry(nowa).or_default().urosla = true;
                }
            }
            Err(e) => {
                self.transakcja(|k| k.paczka_przepadla(&nr, StanPaczki::Wycofana, &zdanie(&e)));
            }
        }
    }

    pub(crate) fn z_plikow(&mut self, z: ZdarzeniePlikow) {
        match z {
            ZdarzeniePlikow::Postep { nr, zrobione, bajty, mb_s, zostalo_s } => {
                let znana = self.baza.widok().paczka(&nr).ok().flatten().filter(|p| p.stan == StanPaczki::Leci);
                let Some(p) = znana else { return }; // spóźniony postęp po wycofaniu
                let w = self.pam.paczki.entry(nr).or_default();
                *w = WLocie { zadanie: w.zadanie.take(), zrobione, mb_s: Some(mb_s), zostalo_s, sprawdza: false, nieudane: 0, urosla: w.urosla };
                // Ostatni bajt to jeszcze nie koniec. O tym, że plik jest cały, mówi dopiero sprawdzenie.
                self.pokaz_plik(&p, (zrobione as f64 / bajty.max(1) as f64).min(0.99), zostalo_s);
            }
            ZdarzeniePlikow::Sprawdzam { nr } => self.pam.paczki.entry(nr).or_default().sprawdza = true,
            ZdarzeniePlikow::OdNowa { nr, powod } => {
                // Spóźniona wieść o paczce, która już się skończyła, wróciłaby na ekran na zawsze
                if let Some(p) = self.baza.widok().paczka(&nr).ok().flatten().filter(|p| p.stan == StanPaczki::Leci) {
                    self.pam.paczki.entry(nr).or_default().zrobione = 0;
                    self.wykonaj(Skutek::Klopot(Klopot::do_zamkniecia(format!("plik {nr}"), Some(p.osoba), powod)));
                }
            }
            ZdarzeniePlikow::Odebrana { nr, gdzie } => {
                self.transakcja(|k| k.odebrana(&nr, &gdzie));
                self.pam.paczki.remove(&nr);
                if let Some(p) = self.baza.widok().paczka(&nr).ok().flatten().filter(|p| p.stan == StanPaczki::Gotowa) {
                    self.pokaz_plik(&p, 1.0, None);
                }
            }
            ZdarzeniePlikow::Przerwana { nr, blad } => {
                self.transakcja(|k| match k.odbierana(&nr)? {
                    Some(p) => k.nie_da_sie(&p, &blad),
                    None => Ok(()),
                });
                self.pam.paczki.remove(&nr);
            }
        }
    }

    fn pokaz_plik(&mut self, p: &PaczkaWBazie, czesc: f64, zostalo_s: Option<u32>) {
        let Ok(Some(o)) = self.baza.widok().osoba(p.osoba) else { return };
        self.wyslij_ruch(ruch_pliku(p, &o, czesc, zostalo_s));
    }
}

fn ruch_pliku(p: &PaczkaWBazie, o: &Osoba, czesc: f64, zostalo_s: Option<u32>) -> Ruch {
    let napis = match zostalo_s {
        _ if czesc >= 1.0 => "gotowe".to_owned(),
        Some(0) => "sprawdzam".to_owned(), // wszystkie bajty już są
        Some(s) if s >= 60 => format!("jeszcze {} min", s.div_ceil(60)),
        Some(s) => format!("jeszcze {s} s"),
        None => String::new(),
    };
    Ruch::Plik {
        nr: p.co.nr,
        kierunek: p.kierunek,
        strona: o.strona,
        kod: o.kod.clone(),
        nazwa: p.co.nazwa.clone(),
        bajty: p.co.bajty,
        czesc: czesc.clamp(0.0, 1.0) as f32,
        napis,
    }
}

/// Ścieżki odebranych załączników, które można pokazać Claude'owi.
pub fn pliki_pytania(k: &Kontekst, pytanie: &Nr) -> Result<Vec<PathBuf>> {
    let mut w = vec![];
    for p in k.w.paczki_pytania(pytanie)?.into_iter().filter(|p| p.kierunek == Kierunek::Od && p.stan == StanPaczki::Gotowa) {
        w.extend(p.sciezki);
    }
    Ok(w)
}

/// Czy ścieżka leży w folderze. Obie są już rozwinięte z dowiązań, a Windows nie odróżnia wielkości liter.
pub fn lezy_w(folder: &Path, plik: &Path) -> bool {
    let male = |p: &Path| p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect::<Vec<_>>();
    male(plik).starts_with(&male(folder))
}
