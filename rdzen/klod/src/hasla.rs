//! Po czym poznać hasło, klucz albo żeton w zwykłym tekście.

use std::{fs::File, io::Read as _, path::Path, sync::LazyLock};

use regex::{Regex, RegexSet, bytes};

/// Klucze razem z treścią i żetony ze stałym początkiem. Tak pewne, że plik z czymś takim nie wchodzi do lustra.
/// Szersze wzory po cichu wycinałyby stamtąd zwykły kod.
const PEWNE: &[&str] = &[
    r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY(?: BLOCK)?-----(?s:.){0,160}?[A-Za-z0-9+/]{40}",
    r"\bsk-(?:ant|proj|svcacct|admin|or)-[A-Za-z0-9_-]{20,}",
    r"\bsk-[A-Za-z0-9]{32,}",
    r"\b(?:gh[pousr]_[A-Za-z0-9]{30,}|github_pat_[A-Za-z0-9_]{30,}|glpat-[A-Za-z0-9_-]{20,})",
    r"\bxox[abeoprs]-[0-9]{6,}[A-Za-z0-9-]{6,}",
    r"\bhooks\.slack\.com/services/T[A-Z0-9]{6,}/B[A-Z0-9]{6,}/[A-Za-z0-9]{16,}",
    r"\b(?:AKIA|ASIA)[A-Z0-9]{16}\b",
    r"\bAIza[A-Za-z0-9_-]{35}",
    r"\b[sr]k_(?:live|test)_[A-Za-z0-9]{20,}",
    r"\bnpm_[A-Za-z0-9]{36}",
    r"\bhf_[A-Za-z0-9]{30,}",
    r"\bSG\.[A-Za-z0-9_-]{16,}\.[A-Za-z0-9_-]{20,}",
    r"\bpypi-AgE[A-Za-z0-9_-]{30,}",
    r"\b(?:AccountKey|SharedAccessKey)=[A-Za-z0-9+/]{40,}",
];

/// Tyle najwyżej czytamy z jednego pliku. Większe to prawie zawsze dane, a odpowiedź i tak przechodzi przez filtr.
const DO_PRZEJRZENIA: u64 = 1 << 20;

/// Czy w pliku tekstowym leży klucz albo żeton, którego nie da się pomylić z niczym innym.
pub fn klucz_w_pliku(p: &Path) -> std::io::Result<bool> {
    static WZORY: LazyLock<bytes::RegexSet> =
        LazyLock::new(|| bytes::RegexSetBuilder::new(PEWNE).unicode(false).build().expect("wzory są stałe"));
    let mut b = vec![];
    File::open(p)?.take(DO_PRZEJRZENIA).read_to_end(&mut b)?;
    Ok(!b.iter().take(8000).any(|&x| x == 0) && WZORY.is_match(&b))
}

/// Czy tekst wygląda, jakby niósł hasło, klucz albo żeton. Pomyłka kosztuje jedno kliknięcie człowieka.
pub fn podejrzane(tekst: &str) -> bool {
    static WZORY: LazyLock<RegexSet> = LazyLock::new(|| {
        let szerokie = [
            r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY",
            r"\bsk-[A-Za-z0-9_-]{16,}",
            r"\b(gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_-]{16,})",
            r"\bxox[abeoprs]-[A-Za-z0-9-]{10,}",
            r"\bAIza[A-Za-z0-9_-]{30,}",
            r"\b(sk|rk|pk)_(live|test)_[A-Za-z0-9]{12,}",
            r"\b(npm|hf)_[A-Za-z0-9]{20,}",
            r"\beyJ[A-Za-z0-9_-]{8,}\.eyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}",
            r"(?i)\b[a-z][a-z0-9+.-]*://[^\s/:@]*:[^\s/:@]{3,}@",
            r"(?i)\bbearer\s+[A-Za-z0-9._~+/-]{20,}",
            r"(?i)\bauthorization\W{1,4}basic\s+[A-Za-z0-9+/]{8,}",
            r"(?i)\b(AccountKey|SharedAccessKey)=[A-Za-z0-9+/]{16,}",
        ];
        RegexSet::new(szerokie.iter().chain(PEWNE)).expect("wzory są stałe")
    });
    WZORY.is_match(tekst) || przypisane(tekst) || w_zdaniu(tekst)
}

const SLOWO: &str = r"(?P<w>pass(?:word|wd|phrase)|pwd|pass|has[łl]o|klucz api|(?:api|access|account|private|secret|master|signing|encryption|app|jwt|license|storage)[ _.-]?key|secret|token|credential)";
/// Cudzysłowy, odwrotne apostrofy i pogrubienie, którymi otacza się nazwy i wartości.
const OZDOBY: &str = r#"["'`*„”“\\]"#;
/// Z granicą, bo szukanie rusza potem od początku wartości. Prawdziwy klucz da się poznać już po dwustu znakach.
const WARTOSC: &str = r#"(?P<v>[^\s"'`„”“]{1,200})"#;

/// Hasło obok swojej nazwy: w ustawieniach, w kodzie, w tabeli, w XML i w poleceniu.
fn przypisane(t: &str) -> bool {
    // Druga rzecz w parze: zapis służy tylko do ustawień, więc hasłem bywa w nim także zwykłe słowo
    static WZORY: LazyLock<[(Regex, bool); 4]> = LazyLock::new(|| {
        let r = |w: String| Regex::new(&format!("(?i){w}")).expect("wzory są stałe");
        let nazwa = format!(r"(?P<p>[\w.$-]*?){SLOWO}(?P<r>[\w.-]*)");
        [
            (r(format!(r"{nazwa}(?P<z>{OZDOBY}*)(?P<s>[ \t]*(?:(?::=|=>|={{1,3}}|\|)[ \t]*|:(?:\*\*)?\s*)|[ \t]+(?:is set to|ma wartość)[ \t]+)(?P<o>{OZDOBY}*){WARTOSC}")), false),
            (r(format!(r#"<(?:\w+:)?{nazwa}(?:\s[^<>]*)?>\s*(?P<v>[^\s<>]+)\s*</"#)), true),
            (r(format!(r#"\b(?:name|key)["']?\s*[:=]\s*["']?{nazwa}["']?[\s,]+["']?value["']?\s*[:=]\s*["']?(?P<v>[^\s"'<>,}}]+)"#)), true),
            (r(format!(r"--{nazwa}[ \t]+{OZDOBY}*{WARTOSC}")), false),
        ]
    });
    WZORY.iter().any(|(wzor, ustawienia)| {
        let mut od = 0;
        while let Some(c) = wzor.captures_at(t, od) {
            let g = |n| c.name(n).map_or("", |m| m.as_str());
            let (Some(calosc), Some(m)) = (c.get(0), c.name("v")) else { break };
            od = m.start(); // wartość bywa zarazem następną nazwą, gdy ta pierwsza jest pusta
            let (przed, slowo, reszta) = (g("p"), g("w"), g("r"));
            // „bypass” i „passport” to inne słowa
            let inne = slowo.eq_ignore_ascii_case("pass") && przed.ends_with(char::is_alphanumeric) && !slowo.starts_with('P');
            if inne || o_hasle(slowo, reszta) {
                continue;
            }
            let (znak, otwarcie, mut v) = (g("s"), g("o"), m.as_str());
            let (rowne, ciasno) = (znak.contains('='), znak == "=");
            let nazwa = [przed, slowo, reszta].concat();
            let krzyczy = !nazwa.contains(char::is_lowercase);
            let (dalej, uciete) = (&t[m.end()..], v.chars().count() == 200);
            let w_cudzyslowie = otwarcie.contains(['"', '\'']) && (uciete || dalej.starts_with(['"', '\'']));
            // Zapis sam w linii albo w odwrotnych apostrofach, jak w pliku z ustawieniami
            let odstep = [' ', '\t', '-'];
            let poczatek = t[..calosc.start()].trim_end_matches(odstep);
            let linia = ["export", "set"].iter().find_map(|x| poczatek.strip_suffix(x)).unwrap_or(poczatek).trim_end_matches(odstep);
            let komentarz = haslo(slowo) && dalej.trim_start_matches([' ', '\t']).starts_with(['#', ';']);
            let sam = (linia.is_empty() || linia.ends_with('\n')) && (uciete || komentarz || konczy_linie(dalej))
                || poczatek.ends_with('`') && dalej.trim_start_matches([' ', '\t']).starts_with('`');
            let polaczenie = ciasno && haslo(slowo) && (t[..calosc.start()].trim_end().ends_with(';') || v.contains(';'));
            let wlasne = ["self.", "this."].iter().any(|x| przed.to_lowercase().starts_with(x));
            // Ze spacjami tak samo wygląda zwykły kod, więc tylko hasło i tylko bez kropki w nazwie
            let luzno = znak.trim() == "=" && haslo(slowo) && !przed.contains('.');
            let slowa = *ustawienia
                || w_cudzyslowie
                || rowne && krzyczy
                || !wlasne && ((ciasno || luzno) && sam || polaczenie)
                || znak.starts_with(':') && !znak.contains('\n') && krzyczy && g("z").is_empty() && sam;
            if !w_cudzyslowie && wywolanie(v) {
                continue;
            }
            // W kodzie i w adresie po wartości idzie zaraz coś następnego
            if !krzyczy && !otwarcie.contains(['"', '\'']) && !(ciasno && sam) {
                v = v.split([';', ',', '|', '&', '=']).next().unwrap_or_default();
            }
            // Sama liczba w zdaniu to częściej czas albo rozmiar: „PASSWORD_RESET_TIMEOUT is set to 259200”
            if wartosc(v, haslo(slowo) && !znak.contains(char::is_alphabetic), slowa) {
                return true;
            }
        }
        false
    })
}

/// „Hasło do bazy to …”, „The database password is …”, „hasło `…`”.
fn w_zdaniu(t: &str) -> bool {
    static WZORY: LazyLock<[Regex; 2]> = LazyLock::new(|| {
        let slowo = r"(?:^|[^\w-])(?P<w>hasł(?:o|em)|haslo|password|passphrase|pwd|klucz api|klucz dostępu|(?:api|access|secret)[ -]key|token|secret)";
        let znak = r"(?P<z>^|\b(?:to|is set to|is|jest|brzmi|ma wartość)|[:=])\s+";
        let r = |w: &str| Regex::new(&format!("(?i){w}")).expect("wzory są stałe");
        [r(slowo), r(&format!("{znak}(?P<o>{OZDOBY}*){WARTOSC}"))]
    });
    WZORY[0].captures_iter(t).filter_map(|c| c.name("w")).any(|w| {
        let (slowo, po) = (w.as_str().to_lowercase(), &t[w.end()..]);
        // Tyle mieści środek zdania razem z całą wartością
        let okno = &po[..po.char_indices().nth(300).map_or(po.len(), |(i, _)| i)];
        let (mut od, mut bylo) = (0, false);
        // Pierwsze „to” albo „is” bywa o czymś innym: „the password to the database is …”
        while let Some(c) = WZORY[1].captures_at(okno, od) {
            let (Some(calosc), Some(m)) = (c.get(0), c.name("v")) else { break };
            let (srodek, znak, otwarcie) = (okno[..calosc.start()].trim_end(), c["z"].to_lowercase(), &c["o"]);
            let (v, dalej) = (m.as_str(), &po[m.end()..]);
            let inne_slowo = !srodek.is_empty() && !okno.starts_with(|c: char| c.is_whitespace() || "*`".contains(c));
            let inna_rzecz = bylo && [", a ", ", and ", " and the "].iter().any(|x| okno[od..calosc.start()].contains(x));
            if inne_slowo || inna_rzecz || srodek.contains(['\n', '.', ':', '=', '|', ';', '?', '!']) || srodek.chars().count() > 41 {
                break;
            }
            (od, bylo) = (m.start(), !znak.is_empty());
            let czego = [" do ", " dla ", " for "].iter().any(|x| srodek.contains(x));
            let pasuje = match &*znak {
                "" => haslo(&slowo) && otwarcie.contains(['"', '\'', '`', '„', '“']) && dalej.starts_with(['"', '\'', '`', '”', '“']),
                // Angielskie „to” znaczy „do”: „send the token to …”
                "to" => czego || slowo.starts_with("has") || slowo.starts_with("klucz"),
                _ => true,
            };
            let konczy = v.ends_with('.') || konczy_linie(dalej);
            let slowa = haslo(&slowo) && czego && (konczy && matches!(&*znak, "to" | "brzmi") || !otwarcie.is_empty());
            let moze_liczba = haslo(&slowo) && !matches!(&*znak, "is set to" | "ma wartość");
            if pasuje && !wywolanie(v) && wartosc(v, moze_liczba, slowa) {
                return true;
            }
        }
        false
    })
}

/// Czy do końca linii nie ma już nic.
fn konczy_linie(t: &str) -> bool {
    let t = t.trim_start_matches(|c: char| c.is_whitespace() && c != '\n');
    t.is_empty() || t.starts_with('\n')
}

/// Kod zamiast wartości: `getPassword()`, `Option<String>`, `os.environ[`.
fn wywolanie(v: &str) -> bool {
    static WZOR: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^[&*!]?[A-Za-z_]\w*(?:(?:\.|::|->|\?\.)\w+)*!?[(\[<{](?:.*[)\]>},])?$").expect("wzór jest stały")
    });
    WZOR.is_match(v.trim_end_matches([';', '.']))
}

/// Hasła wymyśla człowiek, więc bywają krótkie i z samych cyfr. Klucze i żetony już nie.
fn haslo(slowo: &str) -> bool {
    ["pa", "pw", "ha"].iter().any(|p| slowo.get(..2).is_some_and(|s| s.eq_ignore_ascii_case(p)))
}

/// Czy nazwa mówi o haśle, zamiast je nieść: `tokens`, `PASSWORD_MIN_LENGTH`, `tokenUrl`.
fn o_hasle(slowo: &str, reszta: &str) -> bool {
    const OPIS: &[&str] = &[
        "count", "limit", "length", "len", "min", "max", "size", "expire", "expires", "expiry", "expiration", "ttl", "exp", "url", "uri", "link", "name",
        "type", "file", "path", "dir", "field", "header", "policy", "minutes", "seconds", "hours", "days", "ms", "endpoint", "prefix", "suffix",
        "pattern", "enabled", "required", "label", "placeholder", "hint", "error", "id", "ids", "index", "version", "algorithm", "format",
        "encoding", "strength", "provider", "manager", "usage", "budget", "cost", "stdin", "ref",
    ];
    let mala_przed = slowo.ends_with(char::is_lowercase);
    if reszta.starts_with(|c: char| c.is_alphabetic() && !(mala_przed && c.is_uppercase())) {
        return true;
    }
    let mut czlony = String::new();
    let mut mala = mala_przed;
    for c in reszta.chars() {
        if !c.is_alphanumeric() || mala && c.is_uppercase() {
            czlony.push(' ');
        }
        mala = c.is_lowercase();
        czlony.extend(c.is_alphanumeric().then_some(c).into_iter().flat_map(char::to_lowercase));
    }
    czlony.split(' ').any(|c| OPIS.contains(&c))
}

/// Czy to może być prawdziwe hasło, a nie typ, zmienna, kod, ścieżka albo miejsce do wypełnienia. `slowa`: także zwykłe słowo.
fn wartosc(v: &str, haslo: bool, slowa: bool) -> bool {
    static NIE_HASLA: LazyLock<RegexSet> = LazyLock::new(|| {
        RegexSet::new([
            r"^[<{\[(]{1,2}(?:[\w.:-]*[>}\])]{0,2}[;,)]*|\D*)$",
            r"^\$(?:[{(]|[A-Za-z_]\w*(?:[:.]\w+)*$)|^%\w+%?$",
            r"^(?i:self|this|process|env|import|config|cfg|settings|args|req|request|response|data|os|opts|options|user|ctx|state|props)(?:(?:\.|::|->|\?\.)\w+)+$",
            r"(?i)(?:\.|::|->)\w*(?:password|passwd|pwd|pass|token|secret|key|has[łl]o)$",
            r"^\w+(?:::\w+)+$",
            r"://|^(?:~|\.{0,2})/(?:[a-z0-9_.-]+/?)*$|^[A-Za-z]:[\\/]",
            r"^[\w@./\\-]+\.(?:rs|js|ts|tsx|jsx|mjs|py|go|java|kt|cs|cpp|c|h|rb|php|json|ya?ml|toml|md|txt|html|css|sh|ps1|env|xml|ini|cfg|conf|sql|lock|log)(?::\d+(?:-\d+)?)?$",
            r"^[<>~≥≤]?\d{1,6}(?:[-–.]\d{1,4})?(?:ms|s|m|min|h|d|dni|days|hours|znak\w*|char\w*|bit\w*|k|b|kb|mb|bajt\w*|\+|%|x)$",
            r"(?i)^[&*]?(?:hmac-)?(?:u|i|f|int|uint|float|char|n?varchar|str|string|text|binary|bytes?|sha|md|uuid|base|utf|hs|rs|es|ps|argon|bcrypt|scrypt|pbkdf|aes|rsa|ed|oauth|x|v)[-_]?\d{1,4}\w{0,2}(?:[-/][a-z]+)*$",
            r"(?i)^(?:your|twoj|twój|change|example|przyk|xxx|todo|wpisz|insert|placeholder|\*\*\*)",
            r"(?i)^(?:string|str|text|true|false|null|none|nil|undefined|required|optional|wymagan[ey]|opcjonaln[ey]|puste|pusty|brak|empty|hidden|redacted|value|wartość|wartosc|boolean|number|integer|bytes|uuid|hasło|haslo|await|new|input|output)$",
        ])
        .expect("wzory są stałe")
    });
    let v = v.trim_end_matches(['.', ',', ':', ';', '?', '!', '*', '\\']);
    let v = if v.contains('(') { v } else { v.trim_end_matches(')') };
    if v.chars().count() < if haslo { 4 } else { 6 } || NIE_HASLA.is_match(v) {
        return false;
    }
    let cyfr = v.chars().filter(char::is_ascii_digit).count();
    if !v.contains(char::is_alphabetic) {
        return cyfr >= 4 && (haslo || slowa);
    }
    cyfr > 0 || slowa || v.contains(['!', '@', '#', '$', '%', '^', '*', '+', '~'])
}
