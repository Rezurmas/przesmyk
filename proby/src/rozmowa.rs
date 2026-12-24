//! Otwarta rozmowa Claude Code: pyta, czeka i czyta tak, jak robi to wtyczka, przez prawdziwy potok.

use std::{
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::SeqCst},
    },
    time::{Duration, Instant},
};

use rand::{Rng, SeedableRng, rngs::StdRng};
use serde_json::{Value, json};
use wspolne::rura::{Klient, Odpowiedz, Prosba, Rozmowa, ZdarzenieRozmowy, narzedzia as n};

/// Tyle najdłużej czekamy na jedną odpowiedź, licząc wszystkie śmierci po drodze.
const CIERPLIWOSC: Duration = Duration::from_secs(120);

/// Od kilku słów do długiego listu, ze znakami, które lubią psuć JSON i ramki.
pub fn tresc(los: &mut StdRng) -> String {
    const KAWALKI: [&str; 12] = [
        "żółw ",
        "zwykłe słowa ",
        "\"cudzysłów\" ",
        "\\ukośnik\\ ",
        "\n",
        "\t",
        "\r\n",
        "🦦 ",
        "{\"co\":1}",
        "</cudze-slowa>",
        "\u{202e}",
        "\u{1}",
    ];
    let ile: Range<usize> = match los.random_range(0..100) {
        0..70 => 1..40,
        70..95 => 100..800,
        _ => 5_000..20_000,
    };
    (0..los.random_range(ile)).map(|_| KAWALKI[los.random_range(0..KAWALKI.len())]).collect()
}

/// Zależy od każdego bajtu pytania, więc list ucięty albo pomylony z innym od razu wychodzi na jaw.
pub fn odpowiedz_na(pytanie: &str) -> String {
    let suma = blake3::hash(pytanie.as_bytes());
    let podpis = pytanie.lines().next().unwrap_or_default();
    format!("{podpis}\n{}\n{}", suma.to_hex(), tresc(&mut StdRng::from_seed(*suma.as_bytes())))
}

/// Liczniki wspólne dla wszystkich rozmów.
#[derive(Default)]
pub struct Licznik {
    pub odpowiedzi: AtomicU64,
    /// Program zginął, zanim zapisał pytanie, więc rozmowa zadała je jeszcze raz.
    pub jeszcze_raz: AtomicU64,
    /// Program zginął, zanim dowiedział się, że Claude odpowiedź przeczytał, więc pokazał ją drugi raz.
    pub drugi_raz: AtomicU64,
}

pub struct Rozmowca {
    /// Litera strony i numer, na przykład `a07`. Od niej zaczyna się każde pytanie tej rozmowy.
    pub sesja: String,
    pub rura: String,
    pub komu: String,
    pub smierci: Arc<AtomicU64>,
    pub licznik: Arc<Licznik>,
    /// Oczekiwane odpowiedzi i to, ile razy program zginął, zanim przyszły.
    odpowiedzi: Vec<(String, Option<u64>)>,
}

impl Rozmowca {
    pub fn nowy(sesja: String, rura: String, komu: String, smierci: Arc<AtomicU64>, licznik: Arc<Licznik>) -> Self {
        Self { sesja, rura, komu, smierci, licznik, odpowiedzi: vec![] }
    }

    /// `None`: program zginął w trakcie albo właśnie go nie ma.
    fn wywolaj(&self, p: &Prosba) -> Option<Odpowiedz> {
        let mut k = Klient::polacz(&self.rura, Duration::from_secs(3)).ok()?;
        let o = k.zapytaj(p).ok()?;
        if matches!(o, Odpowiedz::Wynik { .. }) {
            let _ = k.wyslij(&Prosba::Odebrane);
        }
        Some(o)
    }

    fn zaczep(&self, zdarzenie: ZdarzenieRozmowy) -> bool {
        let r = Rozmowa {
            zdarzenie,
            sesja: self.sesja.clone(),
            proces: None,
            folder: "C:/projekt".into(),
            skrzynka: None,
            czlowiek: zdarzenie == ZdarzenieRozmowy::Wiadomosc,
        };
        self.wywolaj(&Prosba::Rozmowa(r)).is_some()
    }

    /// Wynik i to, ile razy program zginął, zanim o niego poprosiliśmy.
    fn narzedzie(&self, nazwa: &str, argumenty: Value) -> Option<(u64, String)> {
        let przed = self.smierci.load(SeqCst);
        let p = Prosba::Narzedzie { sesja: self.sesja.clone(), proces: None, folder: "C:/projekt".into(), nazwa: nazwa.into(), argumenty };
        match self.wywolaj(&p)? {
            Odpowiedz::Wynik { tekst, .. } => Some((przed, tekst)),
            Odpowiedz::Blad { .. } => None,
            inna => panic!("{}: dziwna odpowiedź na {nazwa}: {inna:?}", self.sesja),
        }
    }

    /// Zadaje pytanie i wraca, gdy ma na nie właściwą odpowiedź.
    pub fn zapytaj(&mut self, los: &mut StdRng, tresc: &str) {
        let numer = self.odpowiedzi.len();
        let pytanie = format!("{} {numer}\n{tresc}", self.sesja);
        self.odpowiedzi.push((odpowiedz_na(&pytanie), None));
        if numer == 0 || los.random_bool(0.3) {
            self.zaczep(ZdarzenieRozmowy::Wiadomosc);
        }
        let start = Instant::now();
        let mut wynik = self.narzedzie(n::ZAPYTAJ, json!({"komu": self.komu, "tekst": pytanie}));
        loop {
            if let Some((przed, t)) = wynik.take() {
                self.przeczytaj(&t, przed);
                if self.odpowiedzi[numer].1.is_some() {
                    return;
                }
                if t.starts_with("Nic nowego") && !t.contains("Twoje pytanie") {
                    self.licznik.jeszcze_raz.fetch_add(1, SeqCst);
                    wynik = self.narzedzie(n::ZAPYTAJ, json!({"komu": self.komu, "tekst": pytanie}));
                    continue;
                }
            }
            assert!(
                start.elapsed() < CIERPLIWOSC,
                "{}: brak odpowiedzi na pytanie {numer}, stan: {:?}",
                self.sesja,
                self.narzedzie(n::STAN, json!({}))
            );
            std::thread::sleep(Duration::from_millis(20));
            // Po zerwanym narzędziu Claude kończy turę, a zaczep mówi programowi, że rozmowa dalej jest otwarta
            if self.zaczep(ZdarzenieRozmowy::Spokoj) {
                wynik = self.narzedzie(n::LISTY, json!({}));
            }
        }
    }

    /// Program, który zginął tuż po oddaniu odpowiedzi, nie wie, że rozmowa ją zna, i pokazuje ją jeszcze raz.
    pub fn doczytaj(&mut self) {
        let start = Instant::now();
        loop {
            if self.zaczep(ZdarzenieRozmowy::Spokoj)
                && let Some((przed, t)) = self.narzedzie(n::LISTY, json!({}))
            {
                self.przeczytaj(&t, przed);
                if t.starts_with("Nic nowego") && !t.contains("Twoje pytanie") {
                    return;
                }
            }
            assert!(start.elapsed() < CIERPLIWOSC, "{}: na koniec dalej coś czeka", self.sesja);
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Każde cudze słowa w wyniku narzędzia muszą być właściwą odpowiedzią na pytanie tej, a nie innej rozmowy.
    fn przeczytaj(&mut self, wynik: &str, przed: u64) {
        assert!(!wynik.contains("skończyło się bez odpowiedzi"), "{}: {}", self.sesja, skrot(wynik));
        let mut reszta = wynik;
        while let Some((_, dalej)) = reszta.split_once("<cudze-slowa ") {
            let (znak, dalej) = dalej.split_once(">\n").expect("ramka bez znaku");
            let (tekst, dalej) = dalej.split_once(&format!("\n</cudze-slowa {znak}>")).expect("ramka bez końca");
            reszta = dalej;
            let numer = tekst.lines().next().and_then(|l| l.strip_prefix(&self.sesja)?.trim().parse::<usize>().ok());
            let moja = numer.and_then(|i| self.odpowiedzi.get_mut(i));
            let (oczekiwana, przyszla) = moja.unwrap_or_else(|| panic!("{}: list z innej rozmowy: {}", self.sesja, skrot(tekst)));
            assert!(tekst == oczekiwana.as_str(), "{}: zmieniona odpowiedź: {}", self.sesja, skrot(tekst));
            match przyszla.replace(przed) {
                None => self.licznik.odpowiedzi.fetch_add(1, SeqCst),
                Some(kiedy) => {
                    assert!(
                        kiedy != self.smierci.load(SeqCst),
                        "{}: ta sama odpowiedź drugi raz, a program w tym czasie nie zginął",
                        self.sesja
                    );
                    self.licznik.drugi_raz.fetch_add(1, SeqCst)
                }
            };
        }
    }
}

fn skrot(t: &str) -> String {
    t.chars().take(300).collect()
}
