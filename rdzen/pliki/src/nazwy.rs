//! Nazwy, które przyszły od kogoś innego, i nazwy, które program wymyśla sam.

/// Najdłuższa nazwa, jaką przyjmie Windows, w jednostkach UTF-16.
const MAX: usize = 255;

/// Eksplorator czyta takie pliki, gdy tylko pokaże folder, i potrafi przy tym połączyć się z cudzym serwerem.
const SAME_SIE_CZYTAJA: [&str; 5] = [".lnk", ".url", ".scf", ".library-ms", ".searchconnector-ms"];

/// Nazwa bezpieczna na dysku Windows. `None`: tak uczciwy program by jej nie zapisał, bo próbuje wyjść z folderu.
pub fn czysta(n: &str) -> Option<String> {
    let mut c = oczyszczona(n)?;
    let mala = c.to_lowercase();
    // Końcówka „.{CLSID}” robi z pliku albo folderu dowolny element Windows
    let clsid = mala.rfind(".{").is_some_and(|i| mala.len() - i == 39 && mala.ends_with('}'));
    if clsid || SAME_SIE_CZYTAJA.iter().any(|k| mala.ends_with(k)) {
        c.push('_');
    }
    Some(skroc(&c, MAX))
}

/// Tyle robiła z nazwą wersja 0.1.1.
pub fn oczyszczona(n: &str) -> Option<String> {
    if n.is_empty() || n == "." || n == ".." || n.contains(['/', '\\', '\0']) || n.encode_utf16().count() > MAX {
        return None;
    }
    let mut c: String = n.chars().map(|z| if niedobry(z) { '_' } else { z }).collect();
    // Windows po cichu obcina końcowe kropki i odstępy, więc „a.” i „a” byłyby tym samym plikiem
    let zostaje = c.trim_end_matches(['.', ' ']).len();
    let koncowka = c[zostaje..].chars().count();
    c.truncate(zostaje);
    c.extend(std::iter::repeat_n('_', koncowka));
    if urzadzenie(&c) {
        c.insert(0, '_');
    }
    Some(skroc(&c, MAX))
}

fn niedobry(z: char) -> bool {
    // Znaki kierunku pisma pozwalają udawać inne rozszerzenie: program „.exe” wygląda wtedy jak dokument „.pdf”
    z.is_control()
        || matches!(z, '<' | '>' | ':' | '"' | '|' | '?' | '*')
        || matches!(z, '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

/// Nazwy, pod którymi Windows widzi urządzenie, także z rozszerzeniem: „con.txt”.
fn urzadzenie(n: &str) -> bool {
    let rdzen = n.split('.').next().unwrap_or_default().trim_end().to_uppercase();
    if matches!(rdzen.as_str(), "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$") {
        return true;
    }
    let numer = rdzen.strip_prefix("COM").or_else(|| rdzen.strip_prefix("LPT")).unwrap_or_default();
    let mut z = numer.chars();
    matches!((z.next(), z.next()), (Some('0'..='9' | '¹' | '²' | '³'), None))
}

/// Skraca do tylu jednostek UTF-16, zachowując rozszerzenie. Potrzebne tylko wtedy, gdy sami coś do nazwy dopisujemy.
fn skroc(n: &str, ile: usize) -> String {
    let dlugosc = |t: &str| t.encode_utf16().count();
    if dlugosc(n) <= ile {
        return n.to_owned();
    }
    let (rdzen, koncowka) = rozdziel(n);
    // Końcówki, która się nie mieści, nie wolno po prostu odrzucić: z „a.lnk.bbb…” zostałoby samo „a.lnk”
    let (rdzen, koncowka) = if dlugosc(koncowka) < ile { (rdzen, koncowka) } else { (n, "") };
    let mut rdzen = rdzen.to_owned();
    while dlugosc(&rdzen) + dlugosc(koncowka) > ile {
        rdzen.pop();
    }
    rdzen + koncowka
}

/// „raport.pdf” to „raport” i „.pdf”, a „.gitignore” nie ma rozszerzenia.
fn rozdziel(n: &str) -> (&str, &str) {
    match n.rfind('.') {
        Some(i) if i > 0 => n.split_at(i),
        _ => (n, ""),
    }
}

/// „raport.pdf”, „raport (2).pdf”, „raport (3).pdf”.
pub fn z_numerem(n: &str, ktory: u32) -> String {
    if ktory <= 1 { n.to_owned() } else { z_dopiskiem(n, &format!(" ({ktory})")) }
}

/// Dopisek przed rozszerzeniem, a całość nadal mieści się w granicy Windows.
pub fn z_dopiskiem(n: &str, dopisek: &str) -> String {
    let krotsza = skroc(n, MAX.saturating_sub(dopisek.encode_utf16().count()));
    let (rdzen, koncowka) = rozdziel(&krotsza);
    format!("{rdzen}{dopisek}{koncowka}")
}

/// Dwie nazwy o tym samym wyniku Windows może uznać za jedną. Lepiej uznać za takie same o jedną parę za dużo.
pub fn zlozona(n: &str) -> String {
    fn jeden(mut z: impl Iterator<Item = char>, inaczej: char) -> char {
        match (z.next(), z.next()) {
            (Some(c), None) => c,
            _ => inaczej,
        }
    }
    n.chars()
        .map(|c| jeden(c.to_uppercase(), c))
        .map(|c| jeden(c.to_lowercase(), c))
        .collect()
}

/// Jak nazwać całą paczkę: „raport.pdf”, „raport.pdf i 1 inny”, „raport.pdf i 3 inne”, „raport.pdf i 5 innych”.
pub fn paczki(pierwsza: &str, razem: usize) -> String {
    let n = razem.saturating_sub(1);
    let forma = match (n, n % 10, n % 100) {
        (0, ..) => return pierwsza.to_owned(),
        (1, ..) => "inny",
        (_, 2..=4, h) if !(12..=14).contains(&h) => "inne",
        _ => "innych",
    };
    format!("{pierwsza} i {n} {forma}")
}

#[cfg(test)]
mod testy {
    use super::*;

    #[test]
    fn pulapki_windows() {
        for zla in ["", ".", "..", "a/b", r"a\b", "a\0b", r"\\?\C:", &"a".repeat(256)] {
            assert_eq!(czysta(zla), None, "{zla:?}");
        }
        for (n, ma_byc) in [
            ("zażółć gęślą 👨‍👩‍👧.png", "zażółć gęślą 👨‍👩‍👧.png"),
            ("C:", "C_"),
            ("a:b", "a_b"),
            ("koniec.", "koniec_"),
            ("koniec. . ", "koniec____"),
            ("...", "___"),
            ("con", "_con"),
            ("CON .txt", "_CON .txt"),
            ("nul.tar.gz", "_nul.tar.gz"),
            ("com¹", "_com¹"),
            ("LPT0", "_LPT0"),
            ("com10", "com10"),
            ("console", "console"),
            ("faktura\u{202e}fdp.exe", "faktura_fdp.exe"),
            ("a\nb\u{7f}", "a_b_"),
            ("strona.url", "strona.url_"),
            ("Skrót.LNK", "Skrót.LNK_"),
            (".scf", ".scf_"),
            ("a.library-ms", "a.library-ms_"),
            ("a.searchConnector-ms", "a.searchConnector-ms_"),
            ("a.{20D04FE0-3AEA-1069-A2D8-08002B30309D}", "a.{20D04FE0-3AEA-1069-A2D8-08002B30309D}_"),
            ("a.lnk. ", "a.lnk__"),
            ("a.lnk.txt", "a.lnk.txt"),
            ("lnk", "lnk"),
            ("notatki.{szkic}", "notatki.{szkic}"),
        ] {
            assert_eq!(czysta(n).as_deref(), Some(ma_byc), "{n:?}");
        }
    }

    #[test]
    fn numery_i_skracanie() {
        assert_eq!(z_numerem("raport.pdf", 1), "raport.pdf");
        assert_eq!(z_numerem("raport.pdf", 2), "raport (2).pdf");
        assert_eq!(z_numerem("a.tar.gz", 3), "a.tar (3).gz");
        assert_eq!(z_numerem(".gitignore", 2), ".gitignore (2)");
        assert_eq!(z_numerem("folder", 12), "folder (12)");
        let dluga = "ż".repeat(251) + ".pdf";
        let z = z_numerem(&dluga, 2);
        assert_eq!(z.encode_utf16().count(), 255);
        assert!(z.ends_with("ż (2).pdf"));
        assert_eq!(czysta(&("con.".to_owned() + &"a".repeat(251))).unwrap().encode_utf16().count(), 255);
        let skrot = czysta(&("ż".repeat(251) + ".lnk")).unwrap();
        assert!(skrot.encode_utf16().count() == 255 && skrot.ends_with("ż.lnk_"));
        // Skracanie nie może odsłonić końcówki, której przed chwilą nie było na końcu
        let ukryty = "a.lnk.".to_owned() + &"b".repeat(249);
        assert!(z_numerem(&czysta(&ukryty).unwrap(), 10).ends_with('b'));
    }

    #[test]
    fn wielkosc_liter_nie_rozroznia() {
        for (a, b) in [("Raport.PDF", "raport.pdf"), ("ŻÓŁW", "żółw"), ("ẞ", "ß"), ("ſ", "S")] {
            assert_eq!(zlozona(a), zlozona(b), "{a} {b}");
        }
        assert_ne!(zlozona("zolw"), zlozona("żółw"));
    }

    #[test]
    fn nazwa_paczki_po_polsku() {
        let t: Vec<_> = [1, 2, 3, 5, 6, 13, 23, 113].map(|n| paczki("a", n)).into();
        assert_eq!(t, ["a", "a i 1 inny", "a i 2 inne", "a i 4 inne", "a i 5 innych", "a i 12 innych", "a i 22 inne", "a i 112 innych"]);
    }
}
