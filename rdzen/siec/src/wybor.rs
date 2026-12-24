//! Które z kilku połączeń z tą samą osobą jest główne.
//!
//! Obie strony dzwonią do siebie naraz, więc połączeń bywa kilka. Decyduje jedna strona (mniejszy klucz) i tylko ona
//! zamyka zbędne, dlatego nie da się zamykać sobie nawzajem w kółko. Druga strona do czasu ogłoszenia wybiera sama,
//! po tych samych zasadach, ale tylko na własny użytek: listy przyjmuje z każdego żywego połączenia.
//!
//! Tu nie ma czasu ani sieci. Czas zastępuje [`Wybor::pora`], wołana co jakiś czas przez opiekuna osoby.

use std::{cmp::Reverse, collections::BTreeMap};

use wspolne::Nr;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cechy {
    /// Które uruchomienie drugiej strony trzyma to połączenie. Większe znaczy nowsze.
    pub uruchomienie: u64,
    pub wprost: bool,
    /// Dzwonimy obok działającego połączenia w nadziei na drogę wprost. Bez niej ma nie przejmować listów.
    pub proba: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decyzja {
    /// Powiedz drugiej stronie, tym właśnie połączeniem, że jest główne.
    Oglos {
        id: Nr,
        kolejny: u64,
    },
    Zamknij {
        id: Nr,
    },
}

struct Lacze {
    cechy: Cechy,
    /// Było zbędne już przy poprzedniej porze. Dopiero drugi raz z rzędu zamyka, żeby listy w drodze zdążyły dojść.
    zbedne: bool,
}

pub struct Wybor {
    decyduje: bool,
    lacza: BTreeMap<Nr, Lacze>,
    glowne: Option<Nr>,
    /// U decydującego numer ostatniego ogłoszenia, u drugiej strony numer najnowszego, które przyszło.
    kolejny: u64,
    /// Ostatnie przyjęte ogłoszenie, tylko u strony, która nie decyduje.
    ogloszone: Option<Nr>,
    ogloszone_z: u64,
}

impl Wybor {
    pub fn nowy(decyduje: bool) -> Self {
        Self { decyduje, lacza: BTreeMap::new(), glowne: None, kolejny: 0, ogloszone: None, ogloszone_z: 0 }
    }

    pub fn glowne(&self) -> Option<Nr> {
        self.glowne
    }

    pub fn decyduje(&self) -> bool {
        self.decyduje
    }

    pub fn doszlo(&mut self, id: Nr, cechy: Cechy) -> Vec<Decyzja> {
        self.lacza.entry(id).or_insert(Lacze { cechy, zbedne: false });
        self.przelicz()
    }

    pub fn padlo(&mut self, id: Nr) -> Vec<Decyzja> {
        if self.lacza.remove(&id).is_none() {
            return vec![];
        }
        if self.ogloszone == Some(id) {
            // Po restarcie z cofniętym zegarem numery drugiej strony bywają niższe niż dotąd.
            (self.ogloszone, self.ogloszone_z, self.kolejny) = (None, 0, 0);
        }
        self.przelicz()
    }

    pub fn wprost(&mut self, id: Nr, wprost: bool) -> Vec<Decyzja> {
        match self.lacza.get_mut(&id) {
            Some(l) if l.cechy.wprost != wprost => l.cechy.wprost = wprost,
            _ => return vec![],
        }
        self.przelicz()
    }

    /// Próba miała dość czasu na znalezienie drogi wprost. Od teraz jest zwykłym połączeniem, czyli najczęściej zbędnym.
    pub fn koniec_proby(&mut self, id: Nr) -> Vec<Decyzja> {
        match self.lacza.get_mut(&id) {
            Some(l) if l.cechy.proba => l.cechy.proba = false,
            _ => return vec![],
        }
        self.przelicz()
    }

    /// Druga strona ogłosiła główne połączenie. Ogłoszenie przychodzi nim samym, więc starsze może wyprzedzić nowsze.
    pub fn ogloszenie(&mut self, id: Nr, kolejny: u64) -> Vec<Decyzja> {
        let Some(l) = self.lacza.get(&id) else { return vec![] };
        let nowsze = (l.cechy.uruchomienie, kolejny) >= (self.ogloszone_z, self.kolejny);
        if self.decyduje || !nowsze {
            return vec![];
        }
        (self.ogloszone, self.ogloszone_z, self.kolejny) = (Some(id), l.cechy.uruchomienie, kolejny);
        self.przelicz()
    }

    /// Wołana co jakiś czas. Zamyka to, co było zbędne już poprzednio, i powtarza ogłoszenie, bo tamto mogło zginąć.
    pub fn pora(&mut self) -> Vec<Decyzja> {
        let (true, Some(glowne)) = (self.decyduje, self.glowne) else { return vec![] };
        let mut wynik = vec![];
        self.lacza.retain(|id, l| {
            let zbedne = *id != glowne && !l.cechy.proba;
            if zbedne && l.zbedne {
                wynik.push(Decyzja::Zamknij { id: *id });
                return false;
            }
            l.zbedne = zbedne;
            true
        });
        wynik.push(Decyzja::Oglos { id: glowne, kolejny: self.kolejny });
        wynik
    }

    fn najlepsze(&self) -> Option<Nr> {
        let ocena = |id: &Nr, l: &Lacze| (l.cechy.uruchomienie, l.cechy.wprost, !l.cechy.proba, Some(*id) == self.glowne, Reverse(*id));
        self.lacza.iter().max_by_key(|(id, l)| ocena(id, l)).map(|(id, _)| *id)
    }

    fn przelicz(&mut self) -> Vec<Decyzja> {
        let najnowsze = self.lacza.values().map(|l| l.cechy.uruchomienie).max();
        let nowe = match self.ogloszone.and_then(|id| Some((id, self.lacza.get(&id)?))) {
            Some((id, l)) if !self.decyduje && Some(l.cechy.uruchomienie) == najnowsze => Some(id),
            _ => self.najlepsze(),
        };
        if nowe == self.glowne {
            return vec![];
        }
        self.glowne = nowe;
        let Some(id) = nowe else { return vec![] };
        if !self.decyduje {
            return vec![];
        }
        if let Some(l) = self.lacza.get_mut(&id) {
            l.zbedne = false;
            l.cechy.proba = false;
        }
        self.kolejny += 1;
        vec![Decyzja::Oglos { id, kolejny: self.kolejny }]
    }
}

#[cfg(test)]
mod proby {
    use std::collections::{BTreeSet, VecDeque};

    use rand::{Rng, SeedableRng, rngs::StdRng, seq::IndexedRandom};

    use super::*;

    fn cechy(uruchomienie: u64, wprost: bool, proba: bool) -> Cechy {
        Cechy { uruchomienie, wprost, proba }
    }

    fn nr(i: u8) -> Nr {
        Nr([i; 16])
    }

    #[derive(Clone, Copy)]
    enum Zdarzenie {
        Doszlo(Cechy),
        Wprost(bool),
        KoniecProby,
        Ogloszenie(u64),
        Padlo,
    }

    /// Dwa komputery i to, co jest między nimi w drodze. Kolejność zachowana jest tylko w obrębie jednego połączenia
    /// i jednej strony, tak jak naprawdę.
    struct Swiat {
        strony: [Wybor; 2],
        w_drodze: [BTreeMap<Nr, VecDeque<Zdarzenie>>; 2],
        /// Połączenia, które się jeszcze nie skończyły.
        zywe: BTreeSet<Nr>,
        zamkniec: usize,
    }

    impl Swiat {
        fn wykonaj(&mut self, decyzje: Vec<Decyzja>, gina: bool, los: &mut StdRng) {
            for d in decyzje {
                match d {
                    Decyzja::Oglos { id, kolejny } => {
                        if self.zywe.contains(&id) && !(gina && los.random_bool(0.6)) {
                            self.w_drodze[1].entry(id).or_default().push_back(Zdarzenie::Ogloszenie(kolejny));
                        }
                    }
                    Decyzja::Zamknij { id } => {
                        self.zamkniec += 1;
                        self.zywe.remove(&id);
                        self.w_drodze[1].entry(id).or_default().push_back(Zdarzenie::Padlo);
                    }
                }
            }
        }

        fn krok(&mut self, los: &mut StdRng) -> bool {
            let czekaja: Vec<(usize, Nr)> =
                (0..2).flat_map(|s| self.w_drodze[s].iter().filter(|(_, k)| !k.is_empty()).map(move |(id, _)| (s, *id))).collect();
            let Some(&(s, id)) = czekaja.choose(los) else { return false };
            let zd = self.w_drodze[s].get_mut(&id).and_then(VecDeque::pop_front).expect("kolejka niepusta");
            let w = &mut self.strony[s];
            let decyzje = match zd {
                Zdarzenie::Doszlo(c) => w.doszlo(id, c),
                Zdarzenie::Wprost(x) => w.wprost(id, x),
                Zdarzenie::KoniecProby => w.koniec_proby(id),
                Zdarzenie::Ogloszenie(k) => w.ogloszenie(id, k),
                Zdarzenie::Padlo => w.padlo(id),
            };
            assert!(s == 0 || decyzje.is_empty(), "strona, która nie decyduje, niczego nie zamyka i nie ogłasza");
            self.wykonaj(decyzje, true, los);
            true
        }
    }

    #[test]
    fn jednoczesny_start_1000_razy() {
        for ziarno in 0..1000 {
            let mut los = StdRng::seed_from_u64(ziarno);
            let mut sw =
                Swiat { strony: [Wybor::nowy(true), Wybor::nowy(false)], w_drodze: Default::default(), zywe: BTreeSet::new(), zamkniec: 0 };
            // Pierwsze połączenie samo nie padnie, ale może zostać zamknięte jako zbędne, zanim padnie główne.
            let ile = los.random_range(1..=6u8);
            for i in 1..=ile {
                let id = Nr(std::array::from_fn(|_| los.random()));
                sw.zywe.insert(id);
                let proba = i > 1 && los.random_bool(0.4);
                let koncowe = los.random_bool(0.5);
                let ginie = i > 1 && los.random_bool(0.3);
                for s in 0..2 {
                    let k = sw.w_drodze[s].entry(id).or_default();
                    k.push_back(Zdarzenie::Doszlo(cechy(2, los.random_bool(0.3), proba)));
                    for _ in 0..los.random_range(0..3) {
                        k.push_back(Zdarzenie::Wprost(los.random_bool(0.5)));
                    }
                    k.push_back(Zdarzenie::Wprost(koncowe));
                    if proba {
                        k.push_back(Zdarzenie::KoniecProby);
                    }
                    if ginie {
                        k.push_back(Zdarzenie::Padlo);
                    }
                }
                if ginie {
                    sw.zywe.remove(&id);
                }
            }
            // Widma: połączenia z poprzednim uruchomieniem drugiej strony. Ona sama już o nich nie wie.
            for s in 0..2 {
                for _ in 0..los.random_range(0..2) {
                    let id = Nr(std::array::from_fn(|_| los.random()));
                    let k = sw.w_drodze[s].entry(id).or_default();
                    k.push_back(Zdarzenie::Doszlo(cechy(1, los.random_bool(0.7), false)));
                    k.push_back(Zdarzenie::Padlo);
                }
            }

            loop {
                if los.random_bool(0.15) {
                    let d = sw.strony[0].pora();
                    sw.wykonaj(d, true, &mut los);
                }
                if !sw.krok(&mut los) {
                    break;
                }
            }
            // Wtedy obie strony wiedzą, że nie ma nic, i któraś dzwoni jeszcze raz.
            if sw.zywe.is_empty() {
                assert_eq!((sw.strony[0].glowne(), sw.strony[1].glowne()), (None, None), "ziarno {ziarno}");
                sw.zywe.insert(nr(1));
                for s in 0..2 {
                    sw.w_drodze[s].entry(nr(1)).or_default().push_back(Zdarzenie::Doszlo(cechy(2, false, false)));
                }
                while sw.krok(&mut los) {}
            }
            for _ in 0..4 {
                let d = sw.strony[0].pora();
                sw.wykonaj(d, false, &mut los);
                while sw.krok(&mut los) {}
            }

            let [a, b] = &sw.strony;
            assert!(a.glowne().is_some(), "ziarno {ziarno}: nie zostało żadne połączenie");
            assert_eq!(a.glowne(), b.glowne(), "ziarno {ziarno}: każda strona wybrała co innego");
            assert_eq!((a.lacza.len(), b.lacza.len(), sw.zywe.len()), (1, 1, 1), "ziarno {ziarno}: zostało więcej niż jedno");
            assert!(sw.zamkniec < ile as usize + 2, "ziarno {ziarno}: {} zamknięć przy {ile} połączeniach", sw.zamkniec);
        }
    }

    #[test]
    fn zbedne_zamyka_dopiero_druga_pora() {
        let mut w = Wybor::nowy(true);
        w.doszlo(nr(1), cechy(1, true, false));
        assert_eq!(w.doszlo(nr(2), cechy(1, false, false)), vec![]);
        assert_eq!(w.pora(), vec![Decyzja::Oglos { id: nr(1), kolejny: 1 }]);
        assert_eq!(w.pora(), vec![Decyzja::Zamknij { id: nr(2) }, Decyzja::Oglos { id: nr(1), kolejny: 1 }]);
    }

    #[test]
    fn proba_przejmuje_dopiero_z_droga_wprost() {
        let mut w = Wybor::nowy(true);
        w.doszlo(nr(9), cechy(1, false, false));
        assert_eq!(w.doszlo(nr(1), cechy(1, false, true)), vec![]);
        assert_eq!((w.pora(), w.pora()).1.len(), 1, "próby w toku nie zamykamy");
        assert_eq!(w.wprost(nr(1), true), vec![Decyzja::Oglos { id: nr(1), kolejny: 2 }]);
        assert_eq!(w.glowne(), Some(nr(1)));
    }

    #[test]
    fn nowe_uruchomienie_wygrywa_ze_starym_ogloszeniem() {
        let mut w = Wybor::nowy(false);
        w.doszlo(nr(1), cechy(1, true, false));
        w.ogloszenie(nr(1), 7);
        w.doszlo(nr(2), cechy(2, false, false));
        assert_eq!(w.glowne(), Some(nr(2)));
        w.ogloszenie(nr(2), 1);
        w.ogloszenie(nr(1), 8);
        assert_eq!(w.glowne(), Some(nr(2)), "druga strona liczy ogłoszenia od nowa po restarcie");
    }

    #[test]
    fn ogloszenie_wazniejsze_niz_wlasny_wybor() {
        let mut w = Wybor::nowy(false);
        w.doszlo(nr(1), cechy(1, true, false));
        w.doszlo(nr(2), cechy(1, false, false));
        assert_eq!(w.glowne(), Some(nr(1)));
        w.ogloszenie(nr(2), 2);
        assert_eq!(w.glowne(), Some(nr(2)));
        w.ogloszenie(nr(1), 1);
        assert_eq!(w.glowne(), Some(nr(2)), "spóźnione starsze ogłoszenie niczego nie cofa");
        w.padlo(nr(2));
        assert_eq!(w.glowne(), Some(nr(1)));
    }

    #[test]
    fn gdy_glowne_pada_zostaje_drugie() {
        let mut w = Wybor::nowy(true);
        w.doszlo(nr(1), cechy(1, true, false));
        w.doszlo(nr(2), cechy(1, false, false));
        w.pora();
        assert_eq!(w.padlo(nr(1)), vec![Decyzja::Oglos { id: nr(2), kolejny: 2 }]);
        assert_eq!(w.pora().len(), 1, "jedynego połączenia nie zamykamy");
        assert_eq!(w.padlo(nr(2)), vec![]);
        assert_eq!(w.glowne(), None);
    }
}
