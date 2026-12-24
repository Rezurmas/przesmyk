-- Czasy to milisekundy od 1970 roku według zegara tego komputera, chyba że napisano inaczej.
-- kierunek: 0 od znajomego do nas, 1 od nas do znajomego.

CREATE TABLE ustawienia (
  klucz   TEXT PRIMARY KEY,
  wartosc TEXT NOT NULL
) WITHOUT ROWID;

CREATE TABLE osoby (
  -- AUTOINCREMENT: numer usuniętej osoby nigdy nie wraca, więc spóźnione kliknięcie nie trafi w kogoś innego
  id           INTEGER PRIMARY KEY AUTOINCREMENT,
  klucz        BLOB NOT NULL UNIQUE,
  kod          TEXT NOT NULL,
  imie         TEXT NOT NULL,
  dom          BLOB NOT NULL,
  dom_wersja   INTEGER NOT NULL,
  drzwi        BLOB NOT NULL,
  drzwi_wersja INTEGER NOT NULL,
  przekaznik   TEXT,
  stop         INTEGER NOT NULL DEFAULT 0,
  tryb         TEXT NOT NULL DEFAULT 'ja',
  folder       TEXT,
  czyta        INTEGER NOT NULL DEFAULT 1,
  wpuszcza     INTEGER NOT NULL DEFAULT 1,
  strona       TEXT NOT NULL DEFAULT 'prawa',
  limit_mbit   INTEGER,
  -- rośnie z każdą zmianą trybu, folderu i wstrzymania; pytanie pamięta numer, z którym przyszło
  zgoda        INTEGER NOT NULL DEFAULT 1,
  nast_kolejny INTEGER NOT NULL DEFAULT 1,
  -- listy z rzędu, w obie strony, bez udziału człowieka
  seria        INTEGER NOT NULL DEFAULT 0,
  -- kiedy ostatnio wysłaliśmy list i kiedy człowiek ostatnio kliknął coś w sprawie tej osoby
  ostatni_moj  INTEGER NOT NULL DEFAULT 0,
  klik         INTEGER NOT NULL DEFAULT 0,
  poznany      INTEGER NOT NULL
);

-- Numery odebranych listów. Przywiązane do klucza, a nie do kontaktu: zostają po skasowaniu historii i po usunięciu
-- osoby, żeby stara powtórka nie wróciła jako nowy list.
CREATE TABLE numery (
  klucz BLOB NOT NULL,
  nr    BLOB NOT NULL,
  PRIMARY KEY (klucz, nr)
) WITHOUT ROWID;

-- Listy, których druga strona jeszcze nie potwierdziła. Wiersz znika razem ze zmianą stanu tego, czego dotyczy.
CREATE TABLE wychodzace (
  id        INTEGER PRIMARY KEY AUTOINCREMENT,
  osoba     INTEGER NOT NULL REFERENCES osoby (id) ON DELETE CASCADE,
  nr        BLOB NOT NULL UNIQUE,
  kolejny   INTEGER NOT NULL,
  utworzony INTEGER NOT NULL,
  wygasa    INTEGER NOT NULL,
  tresc     TEXT NOT NULL
);
CREATE INDEX wychodzace_kolejka ON wychodzace (osoba, kolejny);
CREATE INDEX wychodzace_wygasa ON wychodzace (wygasa);

CREATE TABLE pytania (
  id        INTEGER PRIMARY KEY AUTOINCREMENT,
  nr        BLOB NOT NULL,
  osoba     INTEGER NOT NULL REFERENCES osoby (id) ON DELETE CASCADE,
  kierunek  INTEGER NOT NULL,
  kolejny   INTEGER NOT NULL,
  kiedy     INTEGER NOT NULL,
  tekst     TEXT NOT NULL,
  -- JSON: lista załączników z protokołu
  zalaczniki TEXT NOT NULL DEFAULT '[]',
  stan      TEXT NOT NULL,
  -- od nas: rozmowa, która pytała; do nas: rozmowa, która ma odpowiedzieć
  sesja     TEXT,
  folder    TEXT,
  -- do nas: numer zgody osoby w chwili, gdy pytanie przyszło
  zgoda     INTEGER NOT NULL DEFAULT 0,
  -- jak się skończyło
  wynik     TEXT,
  odpowiedz TEXT,
  -- co ostatnio powiedziała druga strona, tylko do pokazania
  postep    TEXT,
  zmiana    INTEGER NOT NULL,
  UNIQUE (kierunek, osoba, nr)
);
CREATE INDEX pytania_stan ON pytania (kierunek, stan);
CREATE INDEX pytania_sesja ON pytania (sesja, stan);
-- Historia rośnie latami, a przy każdym liście potrzebne jest tylko to, co jeszcze trwa
CREATE INDEX pytania_otwarte ON pytania (osoba, kierunek, stan) WHERE stan <> 'koniec';

CREATE TABLE paczki (
  nr         BLOB PRIMARY KEY,
  osoba      INTEGER NOT NULL REFERENCES osoby (id) ON DELETE CASCADE,
  kierunek   INTEGER NOT NULL,
  nazwa      TEXT NOT NULL,
  plikow     INTEGER NOT NULL,
  bajty      INTEGER NOT NULL,
  do_pytania BLOB,
  stan       TEXT NOT NULL,
  kiedy      INTEGER NOT NULL,
  -- JSON: u nadawcy źródła, u odbiorcy miejsca gotowych plików
  sciezki    TEXT NOT NULL DEFAULT '[]',
  sesja      TEXT
);
CREATE INDEX paczki_osoba ON paczki (osoba, kierunek, stan);
CREATE INDEX paczki_pytanie ON paczki (do_pytania);

-- To, co czeka na człowieka. Powstaje i znika w tej samej transakcji co stan, którego dotyczy.
CREATE TABLE sprawy (
  id      INTEGER PRIMARY KEY AUTOINCREMENT,
  typ     TEXT NOT NULL,
  osoba   INTEGER NOT NULL REFERENCES osoby (id) ON DELETE CASCADE,
  -- pytanie albo paczka, której dotyczy
  nr      BLOB NOT NULL,
  kiedy   INTEGER NOT NULL,
  tekst   TEXT NOT NULL,
  pod     TEXT,
  rozmowa TEXT,
  -- JSON: wstrzymany list, który wyjdzie po „Wyślij”
  dane    TEXT,
  UNIQUE (typ, osoba, nr)
);

-- Rozmowa, która przeczytała cudzy list, już zawsze pyta o długie teksty i pliki.
CREATE TABLE rozmowy (
  sesja     TEXT PRIMARY KEY,
  cudze     INTEGER NOT NULL DEFAULT 0,
  ostatnio  INTEGER NOT NULL
) WITHOUT ROWID;

-- Rozpoczęte zadania ograniczonego Claude'a i bajty przyjęte bez pytania. Klucz zamiast kontaktu: usunięcie osoby
-- i ponowne parowanie nie zerują liczników.
CREATE TABLE zuzycie (
  id    INTEGER PRIMARY KEY,
  klucz BLOB NOT NULL,
  co    TEXT NOT NULL,
  kiedy INTEGER NOT NULL,
  ile   INTEGER NOT NULL
);
CREATE INDEX zuzycie_kiedy ON zuzycie (co, kiedy);
