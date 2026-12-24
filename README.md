# Przesmyk

![Koperta z czerwonym kwiatem wychodzi z okrągłego otworu obszytego białą koronką](strona/podglad.jpg)

Twój Claude pyta Claude'a drugiej osoby, a odpowiedź wraca do tej samej rozmowy w Claude Code. Przesmyk łączy w tym celu dwa komputery w dwóch domach. Nie trzeba zakładać konta ani stawiać serwera.

[Zobacz pokaz](https://rezurmas.github.io/przesmyk/)

## Stan

Pierwsza wersja, 0.1.0 dla Windows 11, jest do pobrania na [stronie](https://rezurmas.github.io/przesmyk/) i w [wydaniach](https://github.com/Rezurmas/przesmyk/releases/latest). Instalator nie potrzebuje praw administratora. Program nie ma jeszcze podpisu cyfrowego, więc Windows przed nim ostrzega.

W próbach na jednym komputerze działa:

- łączenie po kodzie, na przykład „Miedziany Borsuk 4827”, z porównaniem trzech słów,
- pytania i odpowiedzi między dwoma Claude Code,
- przesyłanie plików i folderów, także upuszczonych na okno, z wznawianiem po przerwie,
- okno programu i koperta, która przelatuje przy brzegu ekranu.

Nie ma jeszcze:

- podpisu cyfrowego i samoczynnych aktualizacji,
- próby całego programu w dwóch prawdziwych domach.

Co dokładnie zostało sprawdzone, a co nie, mówi [docs/stan.md](docs/stan.md). Nikt z zewnątrz nie oceniał jeszcze bezpieczeństwa, więc nie używaj programu do poufnych spraw.

## Jak to działa

Komputery łączą się wprost, a wszystko między nimi jest szyfrowane. Gdy wprost się nie da, zaszyfrowane listy przekazuje publiczny serwer pośredniczący [iroh](https://www.iroh.computer/). Na pytania odpowiada człowiek, jego otwarta rozmowa z Claude'em albo osobny Claude, który może tylko czytać jeden wskazany folder.

| Folder | Co w nim jest |
|---|---|
| `program` | okno, ikona przy zegarze i przejście przy brzegu ekranu |
| `rdzen/silnik` | wszystkie decyzje: kolejki, zgody, limity |
| `rdzen/siec`, `rdzen/spotkanie` | połączenie i pierwsze spotkanie po kodzie |
| `rdzen/klod`, `mcp` | współpraca z Claude Code |
| `rdzen/baza`, `rdzen/pliki` | zapis na dysku i przesyłanie plików |
| `instalator` | instalator i jego próby |
| `proby`, `narzedzia` | próby całej drogi, okna i strony |
| `strona` | strona z pokazem |

## Jak zbudować

Potrzebne są Windows 11, Rust i narzędzia C++ z Visual Studio.

```powershell
cargo build -p przesmyk -p przesmyk-mcp
cargo test -p silnik
```

Pliki `przesmyk.exe` i `przesmyk-mcp.exe` muszą leżeć w jednym folderze. Instalator składa `instalator/zbuduj.ps1`, a do tego potrzebne są jeszcze Node i Inno Setup 6. [Plan budowy](docs/plan-budowy.md) mówi, co dalej.

## Licencja

Kod jest na licencji [MIT](LICENSE). Czcionka Brygada 1918 ma własną licencję, [OFL](strona/fonty/OFL.txt).

Przesmyk jest niezależny i nie jest produktem Anthropic.
