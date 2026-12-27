//! To, co silnik pamięta tylko do zamknięcia. Wszystko, co musi przeżyć restart, jest w bazie.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::PathBuf,
};

use tokio::{sync::mpsc, task::AbortHandle, time::Instant};
use wspolne::{
    Klucz, Nr,
    okno::{Dokad, Karta, Klopot, Laczenie, OtwartaRozmowa, Wtyczka},
    protokol::DecyzjaPaczki,
    rura::Skrzynka,
    styki::{Cel, DecyzjaSpotkania, Przeszkoda, StanLacza},
};

#[derive(Default)]
pub struct Pamiec {
    pub rozmowy: HashMap<String, Zywa>,
    /// Proces Claude Code i rozmowa, która skończyła się w nim ostatnio, dopóki nie zacznie się w nim następna.
    pub skonczone: HashMap<String, String>,
    pub lacza: HashMap<Klucz, StanLacza>,
    pub internet: bool,
    /// Co zamyka drogę wprost. Pod `None` jest to, co przeszkadza po naszej stronie.
    pub przeszkody: HashMap<Option<Klucz>, Przeszkoda>,
    pub zapora: bool,
    pub wtyczka: Option<Wtyczka>,
    /// Narzędzia, które czekają na odpowiedź na konkretne pytanie.
    pub narzedzia: HashMap<u64, Czekajace>,
    /// Wyniki oddane do Claude Code, ale jeszcze bez potwierdzenia odbioru.
    pub niepotwierdzone: HashMap<u64, Vec<i64>>,
    pub przebieg: Option<Przebieg>,
    pub wysylanie: HashMap<i64, Wysylanie>,
    pub paczki: HashMap<Nr, WLocie>,
    pub miejsca_wysylek: HashMap<Klucz, std::sync::Arc<tokio::sync::Semaphore>>,
    /// Co druga strona ostatnio powiedziała o naszej paczce i w którym swoim liście z kolei.
    pub decyzje: HashMap<Nr, (u64, DecyzjaPaczki)>,
    pub spotkanie: Option<Spotkany>,
    pub pukania: Vec<Pukanie>,
    pub klopoty: BTreeMap<String, Klopot>,
    pub karta: Option<NaEkranie>,
    /// Kiedy ostatnio przeleciał list tej osoby i ile ich było szybko po sobie. Od tego zależy tempo następnego.
    pub ostatni_ruch: HashMap<i64, (i64, u32)>,
    /// Przejście jest uchylone, bo druga strona myśli.
    pub uchylone: bool,
}

/// Otwarta rozmowa Claude Code.
#[derive(Clone, Debug)]
pub struct Zywa {
    pub folder: PathBuf,
    pub skrzynka: Option<Skrzynka>,
    pub proces: Option<String>,
    /// Kiedy ostatnio pisał w niej człowiek. Zero: jeszcze nigdy.
    pub czlowiek: i64,
    pub start: i64,
    /// Claude w niej teraz pracuje, od tej chwili. Po przerwaniu klawiszem Esc nikt nam nie mówi, że skończył.
    pub zajeta_od: Option<i64>,
    /// Zadzwoniliśmy, a rozmowa jeszcze nie zajrzała do listów. Drugi dzwonek kazałby jej czytać to samo dwa razy.
    pub dzwonione: Option<i64>,
}

pub struct Czekajace {
    pub pytanie: Nr,
    pub sesja: String,
}

/// Ograniczony Claude, który właśnie pracuje.
pub struct Przebieg {
    pub id: u64,
    pub pytanie: i64,
    pub osoba: i64,
    pub przerwij: AbortHandle,
}

#[derive(Default)]
pub struct Wysylanie {
    pub w_drodze: HashSet<Nr>,
    /// Po nieudanej próbie następna dopiero o tej porze.
    pub nie_wczesniej: Option<Instant>,
    pub nieudane: usize,
    pub pelna_skrzynka: bool,
    /// Koperty, które już przeleciały po ekranie. Ponowna próba tego samego listu leci bez pokazu.
    pub pokazane: HashSet<Nr>,
    /// Koperta tkwi w szparze, bo osoba jest poza zasięgiem.
    pub utknal: bool,
}

#[derive(Default)]
pub struct WLocie {
    pub zadanie: Option<AbortHandle>,
    pub zrobione: u64,
    pub mb_s: Option<f32>,
    pub zostalo_s: Option<u32>,
    pub sprawdza: bool,
    pub nieudane: u32,
    /// Pliki już raz urosły po zapowiedzi i idą od nowa.
    pub urosla: bool,
}

/// Zadanie, które kończy się razem z tym, kto je zlecił.
pub struct Doglad(pub AbortHandle);

impl Drop for Doglad {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Osoba, którą właśnie poznajemy.
pub struct Spotkany {
    pub id: u64,
    /// Trzymane tylko po to, żeby porzucenie spotkania przerwało też jego doglądanie.
    #[allow(dead_code)]
    pub doglad: Doglad,
    pub cel: Option<Cel>,
    pub decyzje: mpsc::Sender<DecyzjaSpotkania>,
    /// Numer kontaktu, gdy oboje już potwierdzili.
    pub osoba: Option<i64>,
    pub laczenie: Laczenie,
}

pub struct Pukanie {
    /// Ujemny, żeby nie pomylił się z numerem sprawy z bazy.
    pub id: i64,
    pub spotkanie: u64,
    pub doglad: Doglad,
    pub decyzje: mpsc::Sender<DecyzjaSpotkania>,
    /// Puste, dopóki druga strona nie udowodni, kim jest. Do tego czasu człowiek nic nie widzi.
    pub kto: Option<(Klucz, String)>,
    pub kiedy: i64,
    /// Powiedzieliśmy „nie teraz” i czekamy już tylko, aż druga strona się o tym dowie.
    pub odprawione: bool,
}

pub struct NaEkranie {
    pub numer: u64,
    pub karta: Karta,
    /// Sprawa, o której mówi karta. Gdy zniknie, karta też.
    pub sprawa: Option<i64>,
    /// Pytanie dla ograniczonego Claude'a, na które ta karta ma „Zatrzymaj”. Znika razem z końcem jego pracy.
    pub pytanie: Option<Nr>,
    pub trzymana: bool,
}

impl Pamiec {
    pub fn polaczony(&self, k: &Klucz) -> bool {
        matches!(self.lacza.get(k), Some(StanLacza::Polaczono { .. }))
    }
    pub fn wprost(&self, k: &Klucz) -> bool {
        matches!(self.lacza.get(k), Some(StanLacza::Polaczono { wprost: true, .. }))
    }

    /// Rozmowa tego narzędzia. Po `/clear` serwer MCP zna stary numer, więc pierwszeństwo ma znak procesu.
    pub fn rozmowa_narzedzia(&self, sesja: &str, proces: Option<&str>) -> String {
        proces
            .and_then(|p| self.rozmowy.iter().filter(|(_, z)| z.proces.as_deref() == Some(p)).max_by_key(|(_, z)| z.start))
            .map(|(s, _)| s.clone())
            .unwrap_or_else(|| sesja.to_owned())
    }

    /// Lista do pokazania. Dwie rozmowy w folderach o tej samej nazwie dostają kolejne numery.
    pub fn otwarte(&self) -> Vec<OtwartaRozmowa> {
        let mut r: Vec<_> = self.rozmowy.iter().collect();
        r.sort_by(|a, b| (a.1.start, a.0).cmp(&(b.1.start, b.0)));
        let mut ile: HashMap<String, u32> = HashMap::new();
        r.into_iter()
            .map(|(id, z)| {
                let folder = nazwa_folderu(&z.folder);
                let n = ile.entry(folder.to_lowercase()).or_default();
                *n += 1;
                OtwartaRozmowa { id: id.clone(), nazwa: if *n == 1 { folder.clone() } else { format!("{folder} ({n})") }, folder }
            })
            .collect()
    }

    pub fn otwarta(&self, sesja: &str) -> bool {
        self.rozmowy.contains_key(sesja)
    }

    /// Rozmowa, której zaproponujemy nowe pytanie.
    pub fn domyslna_rozmowa(&self, dokad: &Dokad) -> Option<String> {
        match dokad {
            Dokad::Ja => None,
            Dokad::Rozmowa { id } if self.otwarta(id) => Some(id.clone()),
            Dokad::Rozmowa { .. } | Dokad::Ostatnia => self.rozmowy.iter().max_by_key(|(s, z)| (z.czlowiek, z.start, *s)).map(|(s, _)| s.clone()),
        }
    }
}

/// Numer zadania, karty, narzędzia i budzika. Nie powtarza się do zamknięcia programu.
pub fn nowe_id() -> u64 {
    static ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Ostatni człon ścieżki, a dla całego dysku jego litera.
pub fn nazwa_folderu(p: &std::path::Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.display().to_string().trim_end_matches('\\').to_owned())
}
