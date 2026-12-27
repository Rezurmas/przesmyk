# Co naprawdę sprawdzone

Każdy warunek przyjęcia ma tu jeden wiersz. **Tak** znaczy: jest polecenie, które to sprawdza, i liczba, którą dało. Gdy czegoś nie da się sprawdzić na jednym komputerze, jest napisane, czego brakuje. Bez wpisu nic nie jest „gotowe”.

## Etap 1. Program, który łączy

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| 10 000 listów z zabijaniem programu w losowych chwilach i na granicach zapisu: żaden nie ginie, nie podwaja się i nie trafia źle | tak | `cargo build -p przesmyk-mcp`, potem `cargo run -p proby --features granice -- 10000`: dwa pełne przebiegi 24.12.2026, razem 20 404 listy i 676 nagłych śmierci programów (270 w losowej chwili, 137 tuż przed zapisem, 133 tuż po nim, 136 tuż po potwierdzeniu). Obie bazy mają każdy list raz, a każda odpowiedź trafiła do rozmowy, która pytała. Program celowo zepsuty tak, żeby potwierdzał przed zapisem, tej próby nie przechodzi. 27.12.2026 na kodzie 0.1.2: 10 202 listy, wszystkie doszły raz |
| 1000 jednoczesnych startów: zawsze to samo jedno połączenie po obu stronach | częściowo | `cargo test -p siec jednoczesny`: 1000 razy sama reguła w pamięci, 30 z 30 na prawdziwych połączeniach w obrębie jednego komputera |
| Najwyżej 20 ms własnej pracy na list, razem z zapisem na dysk | tak | Ta sama próba: pytanie i odpowiedź, czyli dwa listy z zapisami po obu stronach, zajmują razem 5 ms, a 95 na 100 mieści się w 12 ms. Historia 20 000 pytań tego nie zmienia (`cargo test -p baza dluga_historia`) |
| Odmowa zapory jest wyjaśniona w oknie | częściowo | `instalator/sprawdz.ps1` na Windowsie GitHuba: po dodaniu reguły, która blokuje program, on sam ją zauważa. `cargo test -p silnik rada_mowi`: okno dostaje wtedy właściwe zdanie. Obu rzeczy naraz, na oczach człowieka, jeszcze nie było |
| Parowanie: te same słowa po obu stronach, podsłuch w środku widać | tak | `cargo test -p spotkanie`: 20 z 20, prawdziwe połączenia przez przekaźnik na jednym komputerze. Także wtedy, gdy obie osoby pukają naraz albo druga puka po odłożonej karcie. Listy słów są ostateczne i pilnuje ich `cargo test -p wspolne wzorzec` |
| Obcy nie poznaje adresu IP | tak | `cargo test -p siec drzwi_nie_zdradzaja_adresu` i `cargo test -p spotkanie wizytowka_bez_adresu_ip`, na jednym komputerze |
| Gdy pliki nie mają drogi, program mówi, czy to VPN, czy internet z telefonu, i u kogo | częściowo | `cargo test -p siec wyjscie`: 13 opisów kart sieciowych i odczyt karty z tego komputera. `cargo test -p siec o_przeszkodzie`: druga osoba dowiaduje się o zmianie, nawet gdy ta zmiana zerwała połączenie. `cargo test -p silnik rada_mowi`: właściwe zdanie w oknie. Bez prawdziwego VPN-u i bez prawdziwego telefonu |
| Połączenie trzyma się godzinami i wraca po uśpieniu | częściowo | `cargo run -p proby --features granice -- dlugo 120`: dwie godziny, 326 pytań i na każde przyszła odpowiedź. Jedenaście razy programy zamarzały jak przy uśpieniu i najpóźniej 2,5 s po obudzeniu znów rozmawiały. Pamięć do 18 MB. Bez prawdziwego uśpienia i na jednym komputerze |
| Dwa prawdziwe domy | nie | potrzebny drugi komputer |

## Etap 2. Claude po obu stronach

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Pytanie i odpowiedź przez ograniczonego Claude'a wracają do właściwej rozmowy, także przy dwóch w jednym folderze | tak | `cargo build -p przesmyk -p przesmyk-mcp`, potem `cargo test -p proby --test cala_droga -- --ignored`: 12 z 12. Dwa kompletne programy na jednym komputerze, prawdziwe Claude Code po obu stronach, ale z udawanym modelem. Także dwa pytania naraz, pytanie do wyłączonego komputera i własne zasady oraz wtyczki właściciela. Wtyczka działa dalej, gdy program dostanie nowy numer wersji |
| Zmiana folderu albo usunięcie osoby niczego nie wypuszcza | częściowo | `cargo test -p silnik w_trakcie`: gdy w czasie pisania odpowiedzi zmieni się zgoda albo zniknie osoba, odpowiedź nie wychodzi. Z udawanym Claude'em |
| „Zatrzymaj” zatrzymuje odpowiedź w każdej chwili | częściowo | `cargo test -p silnik zatrzym`: gdy pytanie czeka na pliki, gdy czeka na swoją kolej i gdy Claude już pracuje. `node narzedzia/sprawdz-przejscie.mjs`: kliknięcie nie trafia w pytanie, które właśnie weszło na to samo miejsce. Z udawanym Claude'em |
| Próby wycieku z filtrem | częściowo | `cargo test -p silnik po_cudzym_liscie` i `cargo test -p silnik czeka_na_czlowieka`: hasła, długie teksty i pliki po cudzym liście czekają na człowieka. `cargo test -p proby --test cala_droga adres_konta -- --ignored`: prawdziwe Claude Code dopisuje modelowi adres e-mail konta, a odpowiedź z tym adresem nie wychodzi. Filtr zna popularne rodzaje haseł, nie wszystkie. `cargo test -p klod podejrzane`: hasło w ustawieniach, w kodzie, w tabeli i w zdaniu, a zwykłe odpowiedzi przechodzą |
| Prawdziwe Claude Code z wszystkimi wtyczkami, w zwykłym terminalu | częściowo | ta sama próba: dodanie i odłączenie wtyczki, obudzenie otwartej rozmowy późną odpowiedzią. Bez innych wtyczek i bez okna terminala |

## Etap 3. Okno i przejście

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Główne okno wygląda jak makieta, ze wszystkimi ekranami | tak | `node narzedzia/sprawdz-okno.mjs`: 40 ekranów w dwóch wysokościach, także z bardzo długim i złośliwym imieniem. Prawdziwe okno obejrzane na jednym ekranie bez powiększenia |
| Dwa programy poznają się i rozmawiają przez swoje okna | częściowo | ręczna próba 24.12.2026 na jednym komputerze, przez publiczne przekaźniki: poznanie po kodzie, pytanie, odpowiedź wpisana ręcznie, wstrzymanie, wznowienie i ponowne połączenie po starcie. Potem pliki: film 60 MB z postępem w obu oknach, folder, zgoda i odmowa na karcie, wiadomość o odmowie u nadawcy i folder z odebranymi plikami. Kliknięcia wysyłał skrypt. Bez dwóch domów |
| Przejście przy brzegu ekranu i karta | częściowo | `node narzedzia/sprawdz-przejscie.mjs`: 16 scen na udawanym zegarze, z prawej i z lewej strony, bez ruchu i bez karty graficznej. Rozłożona karta różni się od narysowanej o najwyżej 5 pikseli o niewidoczny odcień. Ręczna próba dwóch programów na jednym ekranie: okna stają przy właściwych brzegach i wracają poza ekran, karta staje w wyliczonym miejscu z właściwą treścią, miejsce obok niej należy do programu pod spodem, a klawiatura zostaje tam, gdzie była. Sam lot sfotografowany w dwóch prawdziwych programach, po jednym przy każdym brzegu: pytanie i odpowiedź składają się w kopertę, przechodzą przez koronkę i rozkładają się po drugiej stronie, bez zgubionych klatek. „Odpisz” nacisnął skrypt, nie myszka. Bez drugiego monitora, powiększenia ekranu i gier na pełnym ekranie |
| Przypadkowe kliknięcie w wysuwającą się kartę nic nie robi | częściowo | ta sama próba: pierwsze pół sekundy nie liczy się, a potem przycisk wysyła dokładnie jedno polecenie. Wybór rozmowy na karcie nie był klikany w prawdziwym programie |
| Da się obsłużyć samą klawiaturą | tak | przejście całej drogi w dwóch prawdziwych programach klawiszami Tab, Enter, spacja, Escape i strzałkami: pierwszy start, wpisanie kodu, pukanie, porównanie słów, nazwanie osoby, odpowiedź, odrzucenie i długi list. Klawisze wysyłał skrypt. Wyszły przy tym cztery wady, już naprawione: Escape i F5 kasowały zaczętą odpowiedź, pukanie zabierało klawiaturę temu, kto wpisywał kod, a sam Alt zatrzymywał cały program |
| Okno wychodzi na wierzch, gdy człowiek o nie prosi | tak | prawdziwy program 24.12.2026: przy starcie, przy trzech ponownych uruchomieniach, gdy z przodu był inny program, i po „Odpisz” na karcie. Za każdym razem klawiatura była w oknie. Dwa programy startowały naraz 18 razy i żaden nie stanął |
| Ruch nigdy nie wstrzymuje doręczenia | częściowo | ta sama próba lotu: odpowiedź była u Claude'a po 14 ms, a koperta leciała jeszcze ponad sekundę. Silnik najpierw wysyła list, a dopiero potem mówi o locie |
| 60 Hz i drugi monitor | nie | potrzebny inny monitor |

## Etap 4. Pliki

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Pliki i foldery upuszczone na okno | częściowo | próba prawdziwą myszą 24.12.2026 na jednym komputerze: plik i folder przeciągnięte na osobę doszły do drugiego programu takie same. Zaznaczenie osoby trzyma się przy nieruchomej myszy i gaśnie po wyjściu z okna. `node narzedzia/sprawdz-okno.mjs`: upuszczone obok osoby albo na wstrzymaną nigdzie nie idą. Pliki przeciągało małe okienko próby, nie Eksplorator plików |
| Plik 10 GB, z przerwaniami | częściowo | `cargo test -p proby --test przesylka -- --ignored`: dwa kompletne programy na jednym komputerze, sześć razy zamknięty raz nadawca, raz odbiorca. Za każdym razem ruszył od tego samego miejsca, 10 GB w 62 s, sumy całości równe. Trzy razy powtórzone 27.12.2026 na kodzie 0.1.2: 49, 67 i 103 s. Zabijanie samej części od plików w losowych chwilach: `cargo test -p pliki zabijanie`. Bez prawdziwego łącza między domami |
| 100 000 małych plików | tak | `cargo test -p pliki sto_tysiecy -- --ignored`: spis 3,3 s, wszystko razem ze sprawdzeniem 59 s. Bez prawdziwej sieci |
| Pełny dysk i dwie przesyłki naraz szanują zostawione miejsce | tak | `cargo test -p pliki dysk` i `cargo test -p pliki miejsca`, z udawaną liczbą wolnych bajtów. Raz także na prawdziwym dysku: `cargo test -p pliki prawdziwy_dysk -- --ignored` |
| Żadne dane pliku nie idą przez publiczny przekaźnik | tak | `cargo test -p proby --test przesylka`: 9,7 MB pliku, a przez próbny przekaźnik przeszło w tym czasie 48 KB listów i powitań. Przy 10 GB było to 0,5 MB. `cargo test -p siec plik_idzie_droga_wprost`: plik nie przechodzi na przekaźnik także wtedy, gdy droga wprost zniknie w trakcie |
| Postęp przesyłania idzie równo | częściowo | dwa prawdziwe programy na jednym komputerze 25.12.2026, każda klatka nagrana, 20 MB przy limicie 100 Mb/s: postęp przychodzi co 0,3 s, a kartka przy brzegu i pasek w oknie jadą bez zatrzymania po obu stronach. W wydaniu 0.1.0 postęp skakał co 8 s o 16 MB, a kartka w tym czasie znikała. Trzy pliki naraz: kartka trzyma się jednego i się nie cofa. Po nagłym zamknięciu programu postęp cofa się o to, co dopiero leciało, najwyżej 16 MB. Równej jazdy pilnuje `node narzedzia/sprawdz-przejscie.mjs`. Bez dwóch domów |
| Załączniki do pytań | tak | `cargo test -p proby --test cala_droga zalaczniki -- --ignored`: pytanie rusza dopiero z całym plikiem, a Claude po drugiej stronie go czyta |

## Etap 5. Wydanie

| Warunek | Sprawdzone | Czym i z jakim wynikiem |
|---|---|---|
| Instalacja i odinstalowanie na tym komputerze | częściowo | `cargo test -p proby --test start odinstalowanie` i `cargo test -p proby --test cala_droga odinstalowanie -- --ignored`: prawdziwy program na próbnych danych zamyka się na prośbę, odłącza wtyczkę od prawdziwego Claude Code, a dane zostawia albo kasuje. Sam instalator sprawdza tylko Windows GitHuba, wiersz niżej |
| Czysty Windows | częściowo | `instalator/sprawdz.ps1` przy każdej zmianie na jednorazowym Windowsie GitHuba (Windows Server 2025, nie Windows 11): przejście z ostatniego publicznego wydania na nowe z tym samym kodem, instalacja, aktualizacja przy otwartej rozmowie z Claude Code i odinstalowanie z danymi i bez, na zwykłym koncie bez praw administratora i na koncie z polskimi literami w nazwie folderu. Potem to samo przez okna, klawiaturą i myszą, przy powiększeniu 100, 125 i 150%. Okno programu staje wtedy przy zegarze. 27.12.2026 przeszło to przejście z 0.1.1 na 0.1.2 |
| W gotowym programie nie ma danych z komputera, na którym powstał | tak | `node narzedzia/sprawdz-program.mjs`: ani w instalatorze, ani w zainstalowanych plikach nie ma nazwy konta, komputera i ścieżek |
| Dwie różne wersje i aktualizacja w trakcie | częściowo | 25.12.2026, prawdziwe programy 0.1.0 i 0.1.1 na jednym komputerze i na próbnych danych: pliki doszły w obie strony z tą samą zawartością. Program 0.1.0 zamknięty po 34 z 60 MB i podmieniony na 0.1.1 dokończył odbieranie, z tym samym kodem i bez ponownego łączenia. To samo 27.12.2026 z 0.1.1 i 0.1.2, zamknięte po 18 z 60 MB. Bez dwóch domów |
| Wydania 0.1.0, 0.1.1 i 0.1.2 do pobrania | tak | 24, 25 i 27.12.2026: plik pobrany bez logowania z adresu, do którego prowadzi przycisk na stronie, ma tę samą sumę SHA256 co plik zbudowany i sprawdzony na GitHubie. Program nie ma podpisu, więc Windows ostrzega |
| Aktualizacje | nie | potrzebny klucz wydań, który tworzy właściciel |

## Części sprawdzone osobno

To jeszcze nie są warunki przyjęcia, tylko próby pojedynczych części, 27.12.2026, na kodzie wersji 0.1.2.

| Część | Wynik | Czego w tych próbach nie ma |
|---|---|---|
| Serce programu (`silnik`) | 105 z 105 | prawdziwej sieci, plików i Claude'a: są udawane |
| Zapis na dysku (`baza`) | 13 z 13 | zabijania programu w losowych chwilach. To sprawdza paczka `proby` |
| Łączenie (`siec`) | 72 z 72 | prawdziwych routerów, kart sieciowych i prawdziwego uśpienia |
| Przesyłanie plików (`pliki`) | 61 z 61 | prawdziwej sieci: łącze jest udawane. Z prawdziwą siecią sprawdza to `przesylka` w paczce `proby` |
| Pierwsze spotkanie (`spotkanie`) | 20 z 20 | dwóch prawdziwych domów. Trzy publiczne serwery wizytówek przyjęły i oddały próbną (`--ignored`) |
| Claude Code (`klod`) | 27 z 27 | prawdziwego modelu. Z prawdziwym programem `claude` sprawdza to paczka `proby` |
| Wtyczka (`mcp`) | 8 z 8 | jak wyżej |

## Czego jeszcze nie ma

- Podpisu cyfrowego i samoczynnych aktualizacji.
- Zgadywania portu, które czasem otwiera drogę przez trudny router.
