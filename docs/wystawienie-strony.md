# Jak wystawić stronę

Strona jest pod adresem <https://rezurmas.github.io/przesmyk/>. To gotowe pliki z folderu `strona/`, niczego nie trzeba budować. Po każdej zmianie w tym folderze na gałęzi `main` wystawia je `.github/workflows/strona.yml`. Sam niczego nie sprawdza, więc przed wysłaniem zmian trzeba uruchomić `node narzedzia/sprawdz-strone.mjs`.

## Pierwszy raz, na innym koncie

1. Repozytorium na GitHubie musi być publiczne. Na darmowym koncie Pages nie działa z prywatnego.
2. W repozytorium: Settings, potem Pages, a w polu Source trzeba wybrać „GitHub Actions”.
3. W zakładce Actions uruchomić „strona” jeszcze raz. Pierwsze uruchomienie, sprzed kroku 2, kończy się błędem i tak ma być.
4. Po minucie strona jest pod adresem `https://<konto>.github.io/przesmyk/`.

## Własna domena

Domenę kupuje i opłaca właściciel. Potem u jej sprzedawcy trzeba dodać wpisy:

| Rodzaj | Nazwa | Wartość |
|---|---|---|
| A | @ | 185.199.108.153, 185.199.109.153, 185.199.110.153, 185.199.111.153 |
| AAAA | @ | 2606:50c0:8000::153, 2606:50c0:8001::153, 2606:50c0:8002::153, 2606:50c0:8003::153 |
| CNAME | www | `<konto>.github.io` |

Na końcu w Settings, Pages wpisać domenę w pole Custom domain i zaznaczyć Enforce HTTPS, gdy GitHub na to pozwoli.

## Zanim cokolwiek stanie się publiczne

- Folder `prywatne/` zostaje poza repozytorium. Pilnuje tego `.gitignore`.
- `node narzedzia/sprawdz-strone.mjs` musi kończyć się słowami „Wszystko w porządku”.
- Przycisk pobierania prowadzi do `releases/latest/download/Przesmyk-instalator.exe`, więc plik w każdym wydaniu musi się tak nazywać, a wydanie musi już być, zanim strona pójdzie na `main`.
