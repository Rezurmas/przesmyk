//! Własna reguła prędkości: plik zwalnia sam, zanim listy zaczną czekać w kolejce routera.
//!
//! Raz na obieg sprawdza, o ile opóźnienie urosło ponad spokojne łącze, i dobiera okno tak, żeby w kolejce leżało
//! tyle danych, ile znika w czasie `CEL`. Pojedynczych strat nie bierze za zator, bo na Wi-Fi są codziennością.

use std::time::{Duration, Instant};

/// Ile czasu dane mogą leżeć w kolejce routera.
pub const CEL: Duration = Duration::from_millis(15);
/// Taką część strat uznajemy za zwykłe zakłócenia.
const WOLNO_ZGUBIC: f64 = 0.03;
/// Co ile opróżniamy na chwilę kolejkę i mierzymy spokojne łącze od nowa.
const POMIAR_CO: Duration = Duration::from_secs(10);
/// Jak długo pamiętamy okno, przy którym przelała się krótka kolejka: od i do.
const TRZYMAJ: (Duration, Duration) = (Duration::from_secs(3), Duration::from_secs(12));

#[derive(Debug, Clone)]
pub struct Grzeczny {
    /// Obieg spokojnego łącza.
    baza: Option<Duration>,
    baza_nowa: Option<Duration>,
    pomiar_od: Instant,
    /// Ile obiegów opróżniania jeszcze zostało.
    oproznianie: u8,
    /// Ile obiegów z rzędu zwalniamy, a opóźnienie dalej jest wysokie.
    w_dol: u8,
    okno: u64,
    rozbieg: bool,
    /// Zaraz po rozbiegu schodzimy od razu do właściwego okna, a nie w połowie drogi.
    pelny_krok: bool,
    sufit: Option<(u64, Instant)>,
    trzymaj: Duration,
    /// Trwały zator: okno może być mniejsze niż zwykle, dopóki obieg nie przejdzie bez strat.
    zator: bool,
    dostarczone: u64,
    obieg_od: Instant,
    /// Ile naprawdę przechodzi, w bajtach na sekundę, w ostatnich obiegach.
    tempo: [f64; 10],
    nr_obiegu: usize,
    mtu: u64,
    ostatni_pn: u64,
    koniec_obiegu: u64,
    min_obiegu: Duration,
    probek: u32,
    ograniczony_apka: bool,
    wyslane: u64,
    zgubione: u64,
    straty_w_obiegu: bool,
    srtt: Duration,
}

/// Jedno potwierdzenie odebrania, w tych słowach, których reguła potrzebuje.
pub struct Potwierdzenie {
    pub teraz: Instant,
    pub wyslano: Instant,
    pub bajty: u64,
    pub pn: u64,
    pub ograniczony_apka: bool,
    pub srtt: Duration,
}

impl Grzeczny {
    pub fn nowy(teraz: Instant, mtu: u16) -> Self {
        Self {
            baza: None,
            baza_nowa: None,
            pomiar_od: teraz,
            oproznianie: 0,
            w_dol: 0,
            okno: Self::okno_startowe(mtu),
            rozbieg: true,
            pelny_krok: false,
            sufit: None,
            trzymaj: TRZYMAJ.0,
            zator: false,
            dostarczone: 0,
            obieg_od: teraz,
            tempo: [0.0; 10],
            nr_obiegu: 0,
            mtu: mtu.into(),
            ostatni_pn: 0,
            koniec_obiegu: 0,
            min_obiegu: Duration::MAX,
            probek: 0,
            ograniczony_apka: false,
            wyslane: 0,
            zgubione: 0,
            straty_w_obiegu: false,
            srtt: Duration::ZERO,
        }
    }

    pub fn okno_startowe(mtu: u16) -> u64 {
        32 * u64::from(mtu)
    }

    /// Przejęcie po innej regule w trakcie wysyłania: bez rozbiegu, od okna tamtej, i od razu pomiar spokojnego łącza.
    pub fn przejmij(&mut self, okno: u64, teraz: Instant) {
        self.okno = okno;
        self.rozbieg = false;
        self.pelny_krok = true;
        self.sufit = None;
        self.tempo = [0.0; 10];
        self.dostarczone = 0;
        self.obieg_od = teraz;
        self.zacznij_oproznianie();
        self.nowy_obieg();
    }

    /// Ręczny limit nie robi kolejki, więc okno rosłoby bez końca i wystrzeliło po jego zdjęciu.
    pub fn nie_wiecej(&mut self, okno: u64) {
        self.okno = self.okno.min(okno).max(self.podloga());
    }

    pub fn spokojny_obieg(&self) -> Duration {
        self.baza.unwrap_or(Duration::from_millis(100))
    }

    pub fn srtt(&self) -> Duration {
        self.srtt
    }

    pub fn wyslano(&mut self, bajty: u64, ostatni_pn: u64) {
        self.ostatni_pn = ostatni_pn;
        self.wyslane += bajty;
    }

    pub fn zgubiono(&mut self, bajty: u64, trwale: bool) {
        self.zgubione += bajty;
        self.straty_w_obiegu = true;
        if trwale {
            self.zator = true;
            self.okno = 4 * self.mtu;
        }
    }

    pub fn mtu(&mut self, mtu: u16) {
        self.mtu = mtu.into();
    }

    pub fn potwierdzono(&mut self, p: Potwierdzenie) {
        let probka = p.teraz.saturating_duration_since(p.wyslano);
        let baza = self.baza.map_or(probka, |b| b.min(probka));
        self.baza = Some(baza);
        self.baza_nowa = Some(self.baza_nowa.map_or(probka, |b| b.min(probka)));
        self.srtt = p.srtt;
        self.dostarczone += p.bajty;
        self.min_obiegu = self.min_obiegu.min(probka);
        self.probek += 1;
        self.ograniczony_apka |= p.ograniczony_apka;
        if self.rozbieg && !p.ograniczony_apka {
            self.okno += p.bajty;
            // Pierwsza oznaka kolejki kończy rozbieg od razu, bez czekania na koniec obiegu.
            if self.probek >= 8 && self.min_obiegu > baza + (CEL / 2).max(Duration::from_millis(4)) {
                self.koniec_rozbiegu(p.teraz);
                self.pelny_krok = true;
            }
        }
        if p.pn >= self.koniec_obiegu {
            self.koniec_obiegu(p.teraz, baza);
        }
    }

    pub fn okno(&self) -> u64 {
        let okno = match (self.oproznianie, self.baza) {
            (1.., Some(b)) => (self.okno as f64 * 0.5 * b.as_secs_f64() / (b + CEL).as_secs_f64()) as u64,
            _ => self.okno,
        };
        okno.max(self.podloga())
    }

    /// Poniżej tego nie schodzimy bez trwałego zatoru, żeby krótki list zawsze mieścił się w jednym obiegu.
    fn podloga(&self) -> u64 {
        if self.zator { 4 * self.mtu } else { 10 * self.mtu }
    }

    fn zacznij_oproznianie(&mut self) {
        self.oproznianie = 2;
        self.w_dol = 0;
        self.baza_nowa = None;
    }

    /// Spokojne łącze zmierzyły listy sprzed pliku, więc następny pomiar dopiero za `POMIAR_CO`.
    fn koniec_rozbiegu(&mut self, teraz: Instant) {
        if std::mem::take(&mut self.rozbieg) {
            self.pomiar_od = teraz;
        }
    }

    fn koniec_obiegu(&mut self, teraz: Instant, baza: Duration) {
        let trwal = teraz.saturating_duration_since(self.obieg_od).as_secs_f64();
        if trwal > 0.0 {
            self.nr_obiegu = (self.nr_obiegu + 1) % self.tempo.len();
            self.tempo[self.nr_obiegu] = self.dostarczone as f64 / trwal;
        }
        self.dostarczone = 0;
        self.obieg_od = teraz;
        if !self.straty_w_obiegu {
            self.zator = false;
        }
        if self.oproznianie > 0 {
            self.oproznianie -= 1;
            if self.oproznianie == 0 {
                // Kolejka była pusta, więc to, co zmierzyliśmy, jest nowym spokojnym łączem.
                self.baza = self.baza_nowa.take().or(self.baza);
                self.pomiar_od = teraz;
            }
            // Straty z tego czasu są jeszcze po starej, pełnej kolejce.
            (self.wyslane, self.zgubione) = (0, 0);
            self.nowy_obieg();
            return;
        }
        // Straty oceniamy dopiero na próbce, która coś znaczy: jeden zgubiony pakiet z dwudziestu to jeszcze nie zator.
        let dosc = self.wyslane >= 64 * self.mtu;
        let duzo_strat = dosc && self.zgubione >= 6 * self.mtu && self.zgubione as f64 > WOLNO_ZGUBIC * self.wyslane as f64;
        if dosc {
            (self.wyslane, self.zgubione) = (0, 0);
        }
        if !self.ograniczony_apka || duzo_strat {
            self.dobierz_okno(teraz, baza, duzo_strat);
        }
        self.nowy_obieg();
    }

    fn dobierz_okno(&mut self, teraz: Instant, baza: Duration, duzo_strat: bool) {
        let obieg = self.min_obiegu.as_secs_f64();
        let cel = (baza + CEL).as_secs_f64();
        self.w_dol = if obieg > (baza + CEL * 2).as_secs_f64() { self.w_dol + 1 } else { 0 };
        if duzo_strat {
            // Za dużo strat jak na zakłócenia: kolejka jest krótsza niż `CEL` i się przelewa.
            self.sufit = Some(((self.okno as f64 * 0.93) as u64, teraz + self.trzymaj));
            self.trzymaj = (self.trzymaj * 2).min(TRZYMAJ.1);
            self.okno = (self.okno as f64 * 0.85) as u64;
            self.koniec_rozbiegu(teraz);
        } else if obieg > cel || !self.rozbieg {
            // Okno, przy którym w kolejce leży dokładnie `CEL`, najczęściej w połowie drogi do niego.
            let krok =
                if self.pelny_krok || self.rozbieg { (cel / obieg).clamp(0.3, 1.0) } else { (0.5 + 0.5 * cel / obieg).clamp(0.5, 1.25) };
            self.pelny_krok = false;
            // Drgania Wi-Fi potrafią udawać kolejkę, więc nigdy poniżej tego, co łącze naprawdę przenosi.
            let przenosi = 0.9 * self.tempo.iter().copied().fold(0.0, f64::max) * baza.as_secs_f64();
            self.okno = (self.okno as f64 * krok).max(przenosi.min(self.okno as f64)) as u64;
            if obieg > cel {
                self.koniec_rozbiegu(teraz);
                self.trzymaj = TRZYMAJ.0;
            }
        }
        match self.sufit {
            Some((s, do_kiedy)) if teraz < do_kiedy => self.okno = self.okno.min(s),
            _ => self.sufit = None,
        }
        self.okno = self.okno.max(self.podloga());
        // Po 4 obiegach zwalniania opóźnienie dalej jest wysokie: albo trasa się wydłużyła, albo kolejkę robi ktoś inny.
        // Zamiast zgadywać, opróżniamy własną kolejkę i mierzymy łącze od nowa.
        if !self.rozbieg && (self.w_dol >= 4 || teraz.saturating_duration_since(self.pomiar_od) > POMIAR_CO) {
            self.zacznij_oproznianie();
        }
    }

    fn nowy_obieg(&mut self) {
        self.min_obiegu = Duration::MAX;
        self.probek = 0;
        self.ograniczony_apka = false;
        self.straty_w_obiegu = false;
        self.koniec_obiegu = self.ostatni_pn;
    }
}

#[cfg(test)]
mod proby {
    use std::collections::VecDeque;

    use super::*;

    const MTU: u16 = 1400;

    /// Łącze o stałej prędkości z kolejką, liczone na papierze, bez zegara.
    struct Lacze {
        bajty_s: f64,
        obieg: Duration,
        kolejka: Duration,
        /// Co który pakiet ginie bez powodu.
        gubi_co: u64,
    }

    struct Wynik {
        /// Część prędkości łącza w drugiej połowie próby.
        wykorzystanie: f64,
        /// Mediana czasu w kolejce w drugiej połowie próby.
        kolejka: Duration,
    }

    fn przejedz(g: &mut Grzeczny, l: &Lacze, start: Instant, trwa: Duration) -> Wynik {
        let mut teraz = start;
        let mut wolne = start;
        let mut w_locie: VecDeque<(Instant, Instant, u64, bool)> = VecDeque::new();
        let (mut pn, mut doszlo) = (g.ostatni_pn, 0u64);
        let mut kolejki = vec![];
        let na_drucie = Duration::from_secs_f64(f64::from(MTU) / l.bajty_s);
        while teraz < start + trwa {
            while (w_locie.len() as u64 + 1) * u64::from(MTU) <= g.okno() {
                pn += 1;
                let czeka = wolne.saturating_duration_since(teraz);
                let ginie = czeka > l.kolejka || (l.gubi_co > 0 && pn % l.gubi_co == 0);
                if czeka <= l.kolejka {
                    wolne = wolne.max(teraz) + na_drucie;
                }
                if teraz > start + trwa / 2 {
                    kolejki.push(czeka);
                }
                g.wyslano(MTU.into(), pn);
                w_locie.push_back((wolne + l.obieg, teraz, pn, ginie));
            }
            let Some((kiedy, wyslano, nr, ginie)) = w_locie.pop_front() else { break };
            teraz = teraz.max(kiedy);
            if ginie {
                g.zgubiono(MTU.into(), false);
                continue;
            }
            if teraz > start + trwa / 2 {
                doszlo += u64::from(MTU);
            }
            let srtt = teraz - wyslano;
            g.potwierdzono(Potwierdzenie { teraz, wyslano, bajty: MTU.into(), pn: nr, ograniczony_apka: false, srtt });
        }
        kolejki.sort();
        Wynik { wykorzystanie: doszlo as f64 / (l.bajty_s * trwa.as_secs_f64() / 2.0), kolejka: kolejki[kolejki.len() / 2] }
    }

    fn lacze(mbit: f64, obieg_ms: u64, kolejka_ms: u64, gubi_co: u64) -> Lacze {
        Lacze { bajty_s: mbit * 1e6 / 8.0, obieg: Duration::from_millis(obieg_ms), kolejka: Duration::from_millis(kolejka_ms), gubi_co }
    }

    #[test]
    fn wypelnia_lacze_i_nie_robi_dlugiej_kolejki() {
        for (mbit, obieg) in [(20.0, 20), (100.0, 10), (300.0, 40), (10.0, 80)] {
            let t = Instant::now();
            let w = przejedz(&mut Grzeczny::nowy(t, MTU), &lacze(mbit, obieg, 300, 0), t, Duration::from_secs(30));
            assert!(w.wykorzystanie > 0.9, "{mbit} Mb/s, {obieg} ms: {}", w.wykorzystanie);
            assert!(w.kolejka < CEL * 2, "{mbit} Mb/s, {obieg} ms: {:?}", w.kolejka);
        }
    }

    #[test]
    fn zwykle_straty_nie_zwalniaja() {
        let t = Instant::now();
        let w = przejedz(&mut Grzeczny::nowy(t, MTU), &lacze(100.0, 20, 300, 100), t, Duration::from_secs(20));
        assert!(w.wykorzystanie > 0.85, "{}", w.wykorzystanie);
    }

    #[test]
    fn trwaly_zator_naprawde_zmniejsza_okno() {
        let t = Instant::now();
        let mut g = Grzeczny::nowy(t, MTU);
        g.zgubiono(MTU.into(), true);
        assert_eq!(g.okno(), 4 * u64::from(MTU));
        g.wyslano(MTU.into(), 1);
        let ms = Duration::from_millis;
        for (i, oczekiwane) in [(1, 4), (2, 10)] {
            g.potwierdzono(Potwierdzenie { teraz: t + ms(20 * i), wyslano: t, bajty: 0, pn: i, ograniczony_apka: true, srtt: ms(20) });
            assert!(g.okno() >= oczekiwane * u64::from(MTU));
        }
        assert_eq!(g.okno(), 10 * u64::from(MTU), "obieg bez strat przywraca zwykłą podłogę");
    }

    #[test]
    fn po_przejeciu_ogromnego_okna_szybko_wraca_do_krotkiej_kolejki() {
        let t = Instant::now();
        let mut g = Grzeczny::nowy(t, MTU);
        let l = lacze(50.0, 20, 2000, 0);
        przejedz(&mut g, &l, t, Duration::from_secs(5));
        let t = t + Duration::from_secs(6);
        g.przejmij(8 << 20, t);
        let w = przejedz(&mut g, &l, t, Duration::from_secs(8));
        assert!(w.kolejka < CEL * 2 && w.wykorzystanie > 0.9, "{:?} {}", w.kolejka, w.wykorzystanie);
    }
}
