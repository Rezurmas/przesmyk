# Plan budowy Przesmyku

**Cel:** program dla Windows 11, przez który dwie sparowane osoby łączą swoje Claude Code między domami: pytania, odpowiedzi i pliki, z przejściem przy brzegu ekranu i zgodą człowieka na wszystko, co ważne.

**Budowa:** serce programu (`silnik`) jest jednym wątkiem, który po kolei przyjmuje zdarzenia i sam decyduje, co komu wolno. Sieć, pliki i Claude stoją za stykami z `rdzen/wspolne/src/styki.rs`, więc silnik da się sprawdzić bez internetu i bez Claude'a. Okna niczego nie liczą: dostają gotowy stan, odsyłają polecenia.

**Z czego:** Rust 2024, Tauri 2, WebView2, iroh `=1.7.0`, SQLite, vodozemac `sas`.

Co naprawdę sprawdzone, a co nie, mówi [stan.md](stan.md). Plan opisuje decyzje, nie powtarza kodu.

## Zasady dla każdej części

- Tylko Windows 11, konto zwykłego użytkownika, bez Node i innych dodatków u odbiorcy.
- Nazwy w kodzie po polsku, bez ogonków. Napisy dla człowieka po polsku, bez angielskich słów, długich kresek, samych wielkich liter, odmieniania imion i zgadywania płci.
- Komentarz mówi to, czego nie widać w kodzie. Niczego nie ucinamy po cichu.
- Nic, co przyszło z sieci, z dysku albo od innego procesu, nie może wywrócić programu: bez `unwrap()` i bez indeksowania na takich danych, liczby z sieci dodajemy z nasyceniem.
- Do dziennika nie trafiają treści, nazwy plików, ścieżki, adresy IP, żetony, imiona ani pełne klucze. Wolno: skrót numeru (8 znaków), liczniki, rodzaj błędu, czasy.
- Zgody zmienia tylko główne okno. Ani potok, ani karta, ani sieć nie mają takiego polecenia.
- Próby słuchają tylko na `127.0.0.1` i `::1`, pracują w folderze tymczasowym i nie ruszają prawdziwego `~/.claude` ani danych zwykłego programu (`Profil::nowy("nazwa", Some(folder))`).
- Każda skrzynia ma własne próby. Styki w `wspolne` zmienia tylko jedna osoba naraz.
- Kompilacja: jedna naraz, `-j 4`, wspólny `CARGO_TARGET_DIR`, bez `cargo clean` i bez `cargo update`.

## Na co najbardziej uważać

Pięć rzeczy, o których specyfikacja mówi najmniej, a które najpewniej kogoś ugryzą. Każda ma swoją próbę.

1. **Uśpiony laptop.** Po obudzeniu zegar skoczył, połączenia są martwe, a terminy minęły. Listy mają ruszyć same w kilka sekund, a pytanie nie może wygasnąć tylko dlatego, że komputer spał. Próby: `siec` `po_obudzeniu_dzwoni_od_razu`, `silnik` `sen_nie_wygasza_listow_przed_czasem`.
2. **Źle ustawiony zegar u jednej z osób.** Podpis punktu dopuszcza dobę różnicy, a kolejność listów i wygasanie nie mogą zależeć od cudzego zegara. Próba: `silnik` `zegar_znajomego_nie_ma_znaczenia`.
3. **Drugie konto Windows albo drugi egzemplarz programu.** Dwa konta mają osobne wszystko, a drugi egzemplarz na tym samym koncie tylko pokazuje okno pierwszego. Próby: `wspolne` `profile_nie_wchodza_sobie_w_droge`, `program` `drugi_egzemplarz_pokazuje_okno`.
4. **Folder w OneDrive, na dysku sieciowym albo z plikami tylko w chmurze.** Lustro i wysyłka nie mogą w ciszy ściągać gigabajtów ani zawisnąć. Próby: `klod` `plik_tylko_w_chmurze_pominiety`, `pliki` `plik_tylko_w_chmurze_zglasza_blad`.
5. **Druga osoba ma starszą wersję.** Nieznany rodzaj listu dostaje potwierdzenie i nie blokuje następnych. Próba: `wspolne` `nowszy_program_nie_wywraca_starszego`, `silnik` `nieznany_list_nie_zatrzymuje_kolejki`.

## Decyzje dopisane do specyfikacji

| Miejsce | Decyzja | Dlaczego |
|---|---|---|
| Folder odbioru | `Pobrane\Przesmyk\<imię>` | program nie odmienia imion |
| Dzwonek | „Przesmyk: czeka odpowiedź (Ola). Odczytaj ją narzędziem przesmyk_listy.” | jak wyżej |
| Dane właściciela w odpowiedzi | wprost: wycinamy i wysyłamy, ukryte (base64, od tyłu, z odstępami): wycinamy i pytamy człowieka | ukrycie wygląda na podstęp |
| Zapas dla listów | drugie połączenie między „drzwiami” obu stron, pod osobnym `ALPN` | wystarczą dwa punkty iroh zamiast trzech |
| Oddanie listu Claude'owi | dwa kroki: wynik narzędzia, potem potwierdzenie odebrania | padnięcie w środku nie gubi odpowiedzi |
| Odrzucony załącznik | osobna sprawa „Wyślij bez pliku” albo „Wycofaj pytanie” | specyfikacja daje wybór nadawcy |
| Aktualizacje | wyłączone, dopóki właściciel nie utworzy klucza wydań | tego klucza nie tworzy za niego nikt inny |

## Zadanie 1. Styki (`rdzen/wspolne`)

Daje: `kod::{Kod, Zaproszenie, podpowiedz, trzy_slowa}`, `tozsamosc::{Tozsamosc, PunktPodpisany}`, `protokol::{List, Tresc, Odbior}`, `rura::{Prosba, Odpowiedz, Klient, serwer}`, `okno::{StanOkna, Polecenie, ZKarty, Ruch}`, `styki::{Siec, Odbiorca, Spotkanie, Pliki, Kanal, Klod}`, `profil::Profil`.

- [x] Moduły i ich próby.
- [ ] Prawdziwe listy słów w `slowa/` zamiast zastępczych, potem próba `wzorzec`: stały kod dla stałego klucza, żeby nikt nie zmienił list po wydaniu.

## Zadanie 2. Pierwsze spotkanie (`rdzen/spotkanie`)

Bierze: gotowy punkt iroh działający tylko przez przekaźnik. Daje:

```rust
pub struct Drzwi;
pub struct KonfigDrzwi {
    pub punkt: iroh::Endpoint, pub tozsamosc: Arc<Tozsamosc>, pub kod: Kod, pub katalog: Arc<dyn Katalog>,
    pub przekazniki: Vec<RelayUrl>,  // wszystkie publiczne, do zaproszenia bez wizytówki
    pub granice: Granice,            // czasy i liczby prób, krótsze w próbach
}
impl Drzwi {
    pub fn nowe(k: KonfigDrzwi) -> (Arc<Self>, mpsc::Receiver<styki::Spotkanie>);  // odbiornik: pukania do nas
    pub fn zapukaj(self: &Arc<Self>, cel: Cel) -> styki::Spotkanie;
    pub async fn obsluz(self: &Arc<Self>, p: iroh::endpoint::Connection);          // przyszło połączenie ALPN_DRZWI
    pub fn przyjmuj_nowych(&self, tak: bool);
    pub fn moj_przekaznik(&self, url: RelayUrl);                                   // odświeża wizytówkę
}
#[async_trait] pub trait Katalog: Send + Sync + 'static {
    async fn opublikuj(&self, miejsce: [u8; 32], wizytowka: Vec<u8>) -> anyhow::Result<()>;
    async fn znajdz(&self, miejsce: [u8; 32]) -> Vec<Vec<u8>>;                      // to, co oddał każdy z serwerów
}
pub struct KatalogPkarr;   // co najmniej dwa publiczne przekaźniki pkarr po HTTPS, bez DHT
pub struct KatalogPamiec;  // do prób
```

Próby: `oboje_widza_te_same_slowa`, `podsluch_w_srodku_daje_inne_slowa` (pośrednik kończy obie rozmowy własnymi kluczami), `zobowiazanie_nie_da_sie_zmienic_po_czasie`, `zgoda_jednej_strony_niczego_nie_zapisuje`, `pukanie_naraz_zostaje_jednym`, `odmowa_cisza_i_wylaczone_wygladaja_tak_samo` (także czas odpowiedzi), `czwarta_proba_w_10_minut_odrzucona`, `dwudzieste_pierwsze_w_godzine_odrzucone`, `pukanie_znika_po_minucie`, `cudza_wizytowka_pod_moim_kodem_odrzucona`, `z_kilku_wizytowek_najswiezsza`, `smieci_w_katalogu_nie_licza_kodu_w_nieskonczonosc`, `wizytowka_bez_adresu_ip`, `zerwane_w_trakcie_konczy_po_obu_stronach`.

## Zadanie 3. Połączenia (`rdzen/siec`)

Bierze: zadanie 2, wzory z prób 0A. Daje:

```rust
pub struct Konfig {
    pub tozsamosc: Arc<Tozsamosc>, pub kod: Kod, pub port: Option<u16>, pub przekazniki: Przekazniki,
    pub katalog: Arc<dyn Katalog>, pub tylko_petla: bool, pub przyjmuj_nowych: bool, pub ostatni_przekaznik: Option<String>,
}
pub async fn uruchom(k: Konfig, odbiorca: Arc<dyn Odbiorca>) -> anyhow::Result<(Arc<dyn Siec>, mpsc::Receiver<ZdarzenieSieci>)>;
```

- Wybór głównego połączenia to osobny, czysty moduł `wybor.rs`: zdarzenia wchodzą, decyzje wychodzą, bez czasu i bez sieci w środku. Dzięki temu da się go przejechać tysiącami losowych kolejności.
- Każde połączenie zaczyna się od powitania w obie strony: numer protokołu, podpisane punkty, numer uruchomienia, czasy do przekaźników, zegar. Dopiero po sprawdzeniu podpisu i listy znajomych cokolwiek trafia do `Odbiorca`.
- Pierwszy bajt strumienia mówi, co to: powitanie, list, sterowanie, plik.

Próby: `jednoczesny_start_1000_razy` (moduł `wybor`, losowe kolejności i zgubione ogłoszenia: zawsze to samo jedno połączenie po obu stronach), `jednoczesny_start_na_petli_30_razy` (prawdziwe iroh), `restart_jednej_strony_wraca_w_kilka_sekund`, `po_obudzeniu_dzwoni_od_razu`, `zapas_ratuje_list_gdy_glowna_milknie` (udawane łącze z 0A, przerwa listu poniżej 1 s), `po_wpadce_listy_ida_obiema`, `wstrzymany_nie_trafia_do_odbiorcy`, `obcy_nie_przechodzi_przez_dom`, `stary_podpisany_punkt_odrzucony`, `plik_bez_drogi_wprost_odmawia`, `plik_zrywa_sie_ze_znikajaca_droga`, `duzy_plik_nie_zatrzymuje_listow`, `drzwi_nie_zdradzaja_adresu` (szuka ramek z adresem w odszyfrowanym ruchu obcego, w obie strony), `opis_nie_ma_adresow_ip`.

## Zadanie 4. Pliki (`rdzen/pliki`)

Daje: `pub fn uruchom(roboczy: PathBuf, m: Miejsce) -> anyhow::Result<(Arc<dyn Pliki>, mpsc::UnboundedReceiver<ZdarzeniePlikow>)>`, gdzie `Miejsce` pilnuje wspólnej rezerwacji i zostawia 10 GB (w próbach wolne miejsce podaje próba).

- Paczka to jeden ciąg bajtów wszystkich plików po kolei, cięty na kawałki po 4 MiB, więc tysiąc małych plików idzie tak samo szybko jak jeden duży.
- Mapa kawałków to dopisywany plik obok danych: najpierw dane na dysk, potem wpis.

Próby: `plik_folder_i_puste_foldery_wracaja_takie_same`, `sto_tysiecy_malych_plikow` (oznaczona `ignore`, do uruchomienia osobno), `przerwanie_w_kazdym_miejscu_wznawia`, `zabity_proces_wznawia` (osobny proces, twarde zabicie), `zmienione_zrodlo_zaczyna_od_nowa`, `przeklamany_kawalek_odrzucony`, `bomba_zstd_odrzucona`, `nazwy_pulapki_windows` (`..`, `C:`, `CON`, kropka na końcu, strumień `a:b`, `\\?\`, znak odwracający kierunek, dwie nazwy różne tylko wielkością liter), `dowiazania_pominiete`, `istniejacy_plik_dostaje_2`, `pelny_dysk_nie_psuje_gotowych`, `dwie_przesylki_nie_zjedza_tego_samego_miejsca`, `cudza_paczka_odrzucona`, `oznaczenie_z_internetu`, `plik_tylko_w_chmurze_zglasza_blad`.

## Zadanie 5. Claude (`rdzen/klod`, `mcp`)

Daje: `pub fn uruchom(k: KonfigKlod) -> Arc<dyn Klod>` (ścieżka lustra, folder wtyczki, ścieżka `przesmyk-mcp.exe`, skąd brać program `claude`) i program `przesmyk-mcp.exe` z dwoma poleceniami: `serwer` i `zaczep <start|wiadomosc|spokoj|koniec>`.

- Zaczep kończy się kodem 0 i bez słowa, gdy programu nie ma, w mniej niż 100 ms.
- Ograniczony Claude nie zgłasza się programowi jako rozmowa.

Próby: `mcp_przechodzi_uzgodnienie_i_liste_narzedzi`, `narzedzie_bez_programu_mowi_co_zrobic`, `zaczep_bez_programu_milczy_i_jest_szybki`, `dzwonek_dochodzi_do_gniazda`, `lustro_bez_tajemnic` (`.env*`, klucze, `.git`, `.gitignore` zagnieżdżone i z wyjątkami, `CLAUDE.md`, `.claude`, `.mcp.json`, dowiązania), `lustro_dogrywa_tylko_zmiany`, `lustro_za_duze`, `plik_tylko_w_chmurze_pominiety`, `filtr_wprost_i_ukryte`, `filtr_nie_psuje_zwyklego_tekstu`, `podejrzane_hasla`, `porzucenie_zabija_potomkow`, `srodowisko_tylko_z_listy`. Próby z prawdziwym Claude'em są oznaczone `ignore`, bo zużywają limit właściciela.

## Zadanie 6. Baza i silnik (`rdzen/baza`, `rdzen/silnik`)

Silnik to jeden wątek z kolejką zdarzeń. Każda zmiana to jedna transakcja, a dopiero po niej wychodzi cokolwiek na zewnątrz. Treść od znajomego wychodzi z narzędzia w ramce, która mówi, że to cudze słowa, a nie polecenie.

Próby: `list_zapisany_raz` (ta sama treść dwiema drogami naraz), `odpowiedz_tylko_do_pytajacej_rozmowy`, `dwie_rozmowy_w_jednym_folderze`, `druga_odpowiedz_pominieta`, `odpowiedz_od_innej_osoby_pominieta`, `rowno_po_60_sekundach_jedna_droga`, `wynik_bez_potwierdzenia_wraca_dzwonkiem`, `osmy_dzien`, `wycofany_nie_wraca`, `luka_po_wycofanym_nie_zatrzymuje`, `skrzynka_pelna_nic_nie_gubi`, `zmiana_folderu_w_trakcie_daje_karte`, `usuniecie_osoby_w_trakcie_niczego_nie_wypuszcza`, `limit_prob_liczy_nieudane_i_przezywa_restart`, `po_cudzym_liscie_dlugi_tekst_czeka`, `po_cudzym_liscie_plik_czeka`, `dwunasty_list_zatrzymuje`, `dzwonek_to_nie_czlowiek`, `wznow_wszystkich_nie_budzi_wstrzymanych`, `ponowne_parowanie_niczego_nie_dziedziczy`, `zalacznik_wstrzymuje_pytanie`, `odrzucony_zalacznik_pyta_nadawce`, `trzy_przesylki_naraz_reszta_czeka`, `limit_dobowy_plikow`, `cudza_tresc_nie_zamyka_ramki`, a do tego próby z rozdziału „Na co najbardziej uważać”.

## Zadanie 7. Okno, przejście i ikona (`program`)

Trzy okna z osobnymi prawami: `glowne` (wszystkie polecenia), `karta` (`ZKarty`), `przejscie` (nic nie wysyła). Wygląd z zatwierdzonej makiety. Strony bez skryptów w treści i bez niczego z internetu, ścisła polityka treści, każdy napis z zewnątrz wchodzi jako tekst, nie jako HTML.

Próby: wszystkie ekrany makiety w 384 × 660 i 384 × 520, obsługa samą klawiaturą, złośliwe imię i treść, stan starszy niż pokazany pominięty, przejście nic nie rysuje w spoczynku, ograniczony ruch, karta nie zabiera klawiatury.

## Zadanie 8. Całość bez okna (`proby`)

Dwa programy na jednym komputerze, każdy ze swoim profilem i przekaźnikiem na pętli.

- `10 000 listów` w obie strony, a proces ginie w losowych chwilach i tuż przed zapisem, tuż po nim i tuż po potwierdzeniu: nic nie ginie, nic się nie podwaja, nic nie trafia do złej rozmowy.
- Czas własnej pracy na jeden list razem z zapisem na dysk: najwyżej 20 ms.
- Pełna droga: pytanie, ograniczony Claude, odpowiedź w pytającej rozmowie.

## Zadanie 9. Instalator

Dla jednego użytkownika, bez praw administratora. Odinstalowanie odłącza wtyczkę od Claude Code. W gotowym pliku nie ma nazwy użytkownika ani ścieżek z komputera, na którym powstał (szukane jako UTF-8 i UTF-16).

## Zadanie 10. Trudne routery

Na końcu i z ograniczonym czasem: zgadywanie portu, prośba do routera po kliknięciu, instrukcja ręczna, własny przekaźnik. Bez prawdziwych dwóch domów można sprawdzić tylko udawane routery.
