# Co naprawdę sprawdzone

Każdy warunek przyjęcia ma tu jeden wiersz. **Tak** znaczy: jest polecenie, które to sprawdza, i liczba, którą dało. Gdy czegoś nie da się sprawdzić na jednym komputerze, jest napisane, czego brakuje. Bez wpisu nic nie jest „gotowe”.

## Etap 1. Program, który łączy

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| 10 000 listów z zabijaniem programu w losowych chwilach i na granicach zapisu: żaden nie ginie, nie podwaja się i nie trafia źle | tak | `cargo build -p przesmyk-mcp`, potem `cargo run -p proby --features granice -- 10000`: dwa pełne przebiegi, razem 20 404 listy i 676 nagłych śmierci programów (270 w losowej chwili, 137 tuż przed zapisem, 133 tuż po nim, 136 tuż po potwierdzeniu). Obie bazy mają każdy list raz, a każda odpowiedź trafiła do rozmowy, która pytała. Program celowo zepsuty tak, żeby potwierdzał przed zapisem, tej próby nie przechodzi |
| 1000 jednoczesnych startów: zawsze to samo jedno połączenie po obu stronach | częściowo | `cargo test -p siec jednoczesny`: 1000 razy sama reguła w pamięci, 30 z 30 na prawdziwych połączeniach w obrębie jednego komputera |
| Najwyżej 20 ms własnej pracy na list, razem z zapisem na dysk | tak | Ta sama próba: pytanie i odpowiedź, czyli dwa listy z zapisami po obu stronach, zajmują razem 5 ms, a 95 na 100 mieści się w 12 ms. Historia 20 000 pytań tego nie zmienia (`cargo test -p baza dluga_historia`) |
| Odmowa zapory jest wyjaśniona w oknie | nie | |
| Parowanie: te same słowa po obu stronach, podsłuch w środku widać | tak | `cargo test -p spotkanie`: 19 z 19, prawdziwe połączenia przez przekaźnik na jednym komputerze. Listy słów są ostateczne i pilnuje ich `cargo test -p wspolne wzorzec` |
| Obcy nie poznaje adresu IP | tak | `cargo test -p siec drzwi_nie_zdradzaja_adresu` i `cargo test -p spotkanie wizytowka_bez_adresu_ip`, na jednym komputerze |
| Gdy pliki nie mają drogi, program mówi, czy to VPN, czy internet z telefonu, i u kogo | częściowo | `cargo test -p siec wyjscie`: 13 opisów kart sieciowych i odczyt karty z tego komputera. `cargo test -p siec o_przeszkodzie`: druga osoba dowiaduje się o zmianie, nawet gdy ta zmiana zerwała połączenie. `cargo test -p silnik rada_mowi`: właściwe zdanie w oknie. Bez prawdziwego VPN-u i bez prawdziwego telefonu |
| Dwa prawdziwe domy | nie | potrzebny drugi komputer |

## Etap 2. Claude po obu stronach

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Pytanie i odpowiedź przez ograniczonego Claude'a wracają do właściwej rozmowy, także przy dwóch w jednym folderze | tak | `cargo build -p przesmyk -p przesmyk-mcp`, potem `cargo test -p proby --test cala_droga -- --ignored`: 10 z 10. Dwa kompletne programy na jednym komputerze, prawdziwe Claude Code po obu stronach, ale z udawanym modelem. Także dwa pytania naraz, pytanie do wyłączonego komputera i własne zasady oraz wtyczki właściciela |
| Zmiana folderu albo usunięcie osoby niczego nie wypuszcza | nie | |
| Próby wycieku z filtrem | nie | |
| Prawdziwe Claude Code z wszystkimi wtyczkami, w zwykłym terminalu | częściowo | ta sama próba: dodanie i odłączenie wtyczki, obudzenie otwartej rozmowy późną odpowiedzią. Bez innych wtyczek i bez okna terminala |

## Etap 3. Okno i przejście

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Główne okno wygląda jak makieta, ze wszystkimi ekranami | tak | `node narzedzia/sprawdz-okno.mjs`: 37 ekranów w dwóch wysokościach, także z bardzo długim i złośliwym imieniem. Prawdziwe okno obejrzane na jednym ekranie bez powiększenia |
| Dwa programy poznają się i rozmawiają przez swoje okna | częściowo | ręczna próba 24.12.2026 na jednym komputerze, przez publiczne przekaźniki: poznanie po kodzie, pytanie, odpowiedź wpisana ręcznie, wstrzymanie, wznowienie i ponowne połączenie po starcie. Potem pliki: film 60 MB z postępem w obu oknach, folder, zgoda i odmowa na karcie, wiadomość o odmowie u nadawcy i folder z odebranymi plikami. Kliknięcia wysyłał skrypt. Bez dwóch domów |
| Przejście przy brzegu ekranu i karta | częściowo | `node narzedzia/sprawdz-przejscie.mjs`: 15 scen na udawanym zegarze, z prawej i z lewej strony, bez ruchu i bez karty graficznej. Rozłożona karta różni się od narysowanej o najwyżej 5 pikseli o niewidoczny odcień. Ręczna próba dwóch programów na jednym ekranie: okna stają przy właściwych brzegach i wracają poza ekran, karta staje w wyliczonym miejscu z właściwą treścią, miejsce obok niej należy do programu pod spodem, a klawiatura zostaje tam, gdzie była. Samego lotu w prawdziwym programie nikt jeszcze nie oglądał, a „Odpisz” nacisnął skrypt, nie myszka. Bez drugiego monitora, powiększenia ekranu i gier na pełnym ekranie |
| Przypadkowe kliknięcie w wysuwającą się kartę nic nie robi | częściowo | ta sama próba: pierwsze pół sekundy nie liczy się, a potem przycisk wysyła dokładnie jedno polecenie. Wybór rozmowy na karcie nie był klikany w prawdziwym programie |
| Da się obsłużyć samą klawiaturą | nie | |
| Ruch nigdy nie wstrzymuje doręczenia | nie | |
| 60 Hz i drugi monitor | nie | potrzebny inny monitor |

## Etap 4. Pliki

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Plik 10 GB, z przerwaniami | częściowo | `cargo test -p proby --test przesylka -- --ignored`: dwa kompletne programy na jednym komputerze, sześć razy zamknięty raz nadawca, raz odbiorca. Za każdym razem ruszył od tego samego miejsca, 10 GB w 62 s, sumy całości równe. Zabijanie samej części od plików w losowych chwilach: `cargo test -p pliki zabijanie`. Bez prawdziwego łącza między domami |
| 100 000 małych plików | tak | `cargo test -p pliki sto_tysiecy -- --ignored`: spis 3,3 s, wszystko razem ze sprawdzeniem 59 s. Bez prawdziwej sieci |
| Pełny dysk i dwie przesyłki naraz szanują zostawione miejsce | tak | `cargo test -p pliki dysk` i `cargo test -p pliki miejsca`, z udawaną liczbą wolnych bajtów. Raz także na prawdziwym dysku: `cargo test -p pliki prawdziwy_dysk -- --ignored` |
| Żadne dane pliku nie idą przez publiczny przekaźnik | tak | `cargo test -p proby --test przesylka`: 9,7 MB pliku, a przez próbny przekaźnik przeszło w tym czasie 48 KB listów i powitań. Przy 10 GB było to 0,5 MB |
| Załączniki do pytań | tak | `cargo test -p proby --test cala_droga zalaczniki -- --ignored`: pytanie rusza dopiero z całym plikiem, a Claude po drugiej stronie go czyta |

## Etap 5. Wydanie

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Instalacja i odinstalowanie na tym komputerze | częściowo | `cargo test -p proby --test start odinstalowanie` i `cargo test -p proby --test cala_droga odinstalowanie -- --ignored`: prawdziwy program na próbnych danych zamyka się na prośbę, odłącza wtyczkę od prawdziwego Claude Code, a dane zostawia albo kasuje. Jeszcze bez samego instalatora |
| Czysty Windows | nie | potrzebny inny komputer |
| W gotowym programie nie ma danych z komputera, na którym powstał | nie | |
| Aktualizacje | nie | potrzebny klucz wydań, który tworzy właściciel |

## Części sprawdzone osobno

To jeszcze nie są warunki przyjęcia, tylko próby pojedynczych części, 24.12.2026.

| Część | Wynik | Czego w tych próbach nie ma |
|---|---|---|
| Serce programu (`silnik`) | 59 z 59 | prawdziwej sieci, plików i Claude'a: są udawane |
| Zapis na dysku (`baza`) | 11 z 11 | zabijania programu w losowych chwilach. To sprawdza paczka `proby` |
| Łączenie (`siec`) | 58 z 58 | prawdziwych routerów, kart sieciowych, uśpienia i wielu godzin pracy |
| Przesyłanie plików (`pliki`) | 56 z 56 | prawdziwej sieci: łącze jest udawane. Z prawdziwą siecią sprawdza to `przesylka` w paczce `proby` |
| Pierwsze spotkanie (`spotkanie`) | 19 z 19 | dwóch prawdziwych domów. Trzy publiczne serwery wizytówek przyjęły i oddały próbną (`--ignored`) |
| Claude Code (`klod`) | 13 z 13 | prawdziwego modelu. Z prawdziwym programem `claude` sprawdza to paczka `proby` |
| Wtyczka (`mcp`) | 7 z 7 | jak wyżej |

## Czego jeszcze nie ma

- Instalatora i aktualizacji.
- Zgadywania portu, które czasem otwiera drogę przez trudny router.
- Okna otwieranego przy zegarze i upuszczania plików na okno.
