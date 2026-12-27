//! To, co dzieje się z osobą z upływem czasu: cisza, dzwonienie, końce prób i przenosiny.

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use iroh::{EndpointAddr, EndpointId, RelayUrl, TransportAddr};
use wspolne::styki::Predkosc;

use super::{Osoba, Stan, Tor, TorStan};
use crate::{dzwonienie::Potrzeba, ramka, sterowanie::Sterowanie};

/// Mniejszej różnicy w obiegu nikt nie poczuje, a przenosiny kosztują nowe połączenie.
const WYRAZNIE_BLIZEJ_MS: u32 = 30;

/// Dokąd i jak zadzwonić.
pub struct Telefon {
    pub adres: EndpointAddr,
    pub proba: bool,
    pub predkosc: Predkosc,
}

impl Osoba {
    pub(super) async fn opiekun(self: Arc<Self>) {
        loop {
            self.takt(Instant::now());
            tokio::select! {
                biased;
                _ = self.brama.zamknieta() => return,
                _ = self.budzik.notified() => {}
                _ = tokio::time::sleep(self.wezel.czasy.takt) => {}
            }
        }
    }

    fn takt(self: &Arc<Self>, teraz: Instant) {
        let mut stan = self.stan();
        if stan.zamknieta {
            return;
        }
        self.zglos_zmiany(&mut stan, false);
        let pora = teraz.saturating_duration_since(stan.ostatnia_pora) >= self.wezel.czasy.pora;
        if pora {
            stan.ostatnia_pora = teraz;
            self.przenies_na_blizszy_przekaznik(&mut stan, teraz);
        }
        // Gdy cały komputer przystanął, druga strona nie miała jak przysłać czegokolwiek, więc długa dziura to nie cisza.
        let minelo = teraz.saturating_duration_since(stan.ostatni_takt).min(self.wezel.czasy.takt * 2);
        stan.ostatni_takt = teraz;
        for tor in [Tor::Dom, Tor::Zapas] {
            self.sprawdz_cisze(&mut stan, tor, minelo);
            let t = stan.tor(tor);
            let granica = self.wezel.czasy.proba_wprost;
            let dosc: Vec<_> = t.lacza.values_mut().filter(|w| w.proba_trwa && teraz.saturating_duration_since(w.od) >= granica).collect();
            let mut decyzje = vec![];
            for w in dosc {
                w.proba_trwa = false;
                decyzje.extend(t.wybor.koniec_proby(w.l.id));
            }
            if pora {
                decyzje.extend(t.wybor.pora());
            }
            self.wykonaj(&mut stan, tor, decyzje);
            if pora {
                self.powiedz_o_przeszkodzie(&mut stan, tor);
            }
            self.moze_zadzwon(&mut stan, tor);
        }
        self.zglos_stan(&mut stan, true);
    }

    /// Zmiana zwykle zrywa połączenia, a z nimi ginie wiadomość o niej, więc każde główne mówi o bieżącym stanie od nowa.
    fn powiedz_o_przeszkodzie(&self, stan: &mut Stan, tor: Tor) {
        let (nr, jaka) = self.wezel.przeszkoda();
        let t = stan.tor(tor);
        let glowne = t.wybor.glowne();
        if let Some(w) = glowne.and_then(|id| t.lacza.get_mut(&id))
            && w.przeszkoda_nr != nr
        {
            w.przeszkoda_nr = nr;
            self.wyslij(w.l.clone(), Sterowanie::Przeszkoda { kolejny: nr, jaka });
        }
    }

    /// Żywe połączenie nie zmienia samo przekaźnika, choćby obie osoby przeniosły się już do bliższego. Gdy różnicę
    /// czuć, zamykamy jeden tor i od razu dzwonimy od nowa, a listy idą w tym czasie drugim.
    fn przenies_na_blizszy_przekaznik(&self, stan: &mut Stan, teraz: Instant) {
        let c = &self.wezel.czasy;
        if !stan.tor_dom.wybor.decyduje() || stan.ostatnie_przenosiny.is_some_and(|o| teraz.saturating_duration_since(o) < c.przenosiny_co)
        {
            return;
        }
        let Some(cel) = stan.przekaznik.clone() else { return };
        let moje = self.wezel.przekaznik().czasy;
        let koszt = |url: &RelayUrl| Some(moje.get(url)?.saturating_add(*stan.czasy.get(url)?));
        let warto = |t: &TorStan| {
            let teraz = t.glowne().and_then(|l| l.przekaznik()).filter(|u| *u != cel).and_then(|u| koszt(&u));
            teraz.zip(koszt(&cel)).is_some_and(|(teraz, potem)| potem.saturating_add(WYRAZNIE_BLIZEJ_MS) < teraz)
        };
        let tor = match (stan.tor_dom.glowne().is_some(), stan.tor_zapas.glowne().is_some()) {
            (true, true) if warto(&stan.tor_dom) => Tor::Dom,
            (true, true) if warto(&stan.tor_zapas) => Tor::Zapas,
            _ => return,
        };
        stan.ostatnie_przenosiny = Some(teraz);
        tracing::debug!(osoba = %self.klucz.krotko(), ?tor, "przenosiny na bliższy przekaźnik");
        let lacza: Vec<_> = stan.tor(tor).lacza.values().map(|w| w.l.clone()).collect();
        for l in lacza {
            l.p.close(ramka::KOD_ZBEDNE, b"");
            self.usun(stan, tor, l.id);
        }
    }

    /// Połączenie, w którym od dawna nic nie przyszło, jest martwe, nawet jeśli biblioteka jeszcze o tym nie wie.
    fn sprawdz_cisze(&self, stan: &mut Stan, tor: Tor, minelo: Duration) {
        let c = &self.wezel.czasy;
        let mut martwe = vec![];
        for w in stan.tor(tor).lacza.values_mut() {
            let pakiety = w.l.odebranych_pakietow();
            if pakiety != w.pakiety {
                (w.pakiety, w.cisza, w.zapytane) = (pakiety, Duration::ZERO, false);
                continue;
            }
            w.cisza += minelo;
            if w.cisza >= c.cisza_koniec {
                martwe.push(w.l.clone());
            } else if w.cisza >= c.cisza_puls && !w.zapytane {
                w.zapytane = true;
                self.wyslij(w.l.clone(), Sterowanie::Puls);
            }
        }
        for l in martwe {
            tracing::debug!(osoba = %self.klucz.krotko(), ?tor, "połączenie zamilkło");
            l.p.close(ramka::KOD_PRZERWANE, b"");
            self.usun(stan, tor, l.id);
        }
    }

    fn moze_zadzwon(self: &Arc<Self>, stan: &mut Stan, tor: Tor) {
        let teraz = self.wezel.teraz();
        let t = stan.tor(tor);
        if t.dzwoni() {
            return;
        }
        let potrzeba = match (t.glowne(), tor) {
            (None, _) => Potrzeba::Poza,
            (Some(l), Tor::Dom) if l.wprost().is_none() => Potrzeba::Wprost,
            _ => Potrzeba::Nic,
        };
        if !t.rytm.dzwonic(potrzeba, teraz, &self.wezel.czasy) {
            return;
        }
        let nieudanych = t.rytm.proby().saturating_sub(1);
        tracing::debug!(osoba = %self.klucz.krotko(), ?tor, ?potrzeba, nieudanych, "dzwonię");
        let punkt = if tor == Tor::Dom { stan.dom.punkt } else { stan.drzwi.punkt };
        let Ok(id) = EndpointId::from_bytes(punkt.bajty()) else { return };
        // Osoba mogła przenieść się gdzieś, kiedy nas nie było, więc co trzecia próba pyta przy wszystkich przekaźnikach.
        let mut adresy: Vec<TransportAddr> = match &stan.przekaznik {
            Some(u) if nieudanych % 3 != 2 || potrzeba == Potrzeba::Wprost => vec![TransportAddr::Relay(u.clone())],
            znany => znany.iter().cloned().chain(self.wezel.lista.adresy()).map(TransportAddr::Relay).collect(),
        };
        if tor == Tor::Dom {
            adresy.extend(stan.adresy.iter().copied().map(TransportAddr::Ip));
        }
        let telefon = Telefon { adres: EndpointAddr::from_parts(id, adresy), proba: potrzeba == Potrzeba::Wprost, predkosc: stan.predkosc };
        let zadanie = self.zadania.spawn(self.clone().zadzwon(tor, telefon));
        stan.tor(tor).dzwoni = Some(zadanie.abort_handle());
    }
}
