//! The scanner of `plugin_names.rs`: the string literals of a Rust source, from its text alone.

#[derive(Debug, PartialEq)]
enum Tok {
    Ident(String),
    Punct(char),
    Str(String),
}

/// The tokens of Rust `text`: names, single characters and string contents (plain, raw and
/// byte strings, escapes folded roughly). Comments, char literals and lifetime quotes are dropped.
fn lex(text: &str) -> Vec<Tok> {
    let c: Vec<char> = text.chars().collect();
    let at = |i: usize| c.get(i).copied().unwrap_or('\0');
    let mut out = Vec::new();
    let mut i = 0;
    while i < c.len() {
        let ch = c[i];
        if ch == '/' && at(i + 1) == '/' {
            while i < c.len() && c[i] != '\n' {
                i += 1;
            }
        } else if ch == '/' && at(i + 1) == '*' {
            let mut depth = 0;
            while i < c.len() {
                if c[i] == '/' && at(i + 1) == '*' {
                    depth += 1;
                    i += 2;
                } else if c[i] == '*' && at(i + 1) == '/' {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if let Some((content, end)) = string_at(&c, i) {
            out.push(Tok::Str(content));
            i = end;
        } else if ch == '\'' {
            i = after_quote(&c, i);
        } else if ch.is_alphanumeric() || ch == '_' {
            let start = i;
            while i < c.len() && (c[i].is_alphanumeric() || c[i] == '_') {
                i += 1;
            }
            out.push(Tok::Ident(c[start..i].iter().collect()));
        } else {
            if !ch.is_whitespace() {
                out.push(Tok::Punct(ch));
            }
            i += 1;
        }
    }
    out
}

/// The string literal that starts at `i` (`"…"`, `b"…"`, `c"…"`, `r#"…"#`, `br"…"`): its content
/// and the index after it.
fn string_at(c: &[char], i: usize) -> Option<(String, usize)> {
    let at = |k: usize| c.get(k).copied().unwrap_or('\0');
    let mut j = i;
    if matches!(at(j), 'b' | 'c') {
        j += 1;
    }
    let raw = at(j) == 'r';
    let mut hashes = 0;
    if raw {
        j += 1;
        while at(j) == '#' {
            hashes += 1;
            j += 1;
        }
    }
    if at(j) != '"' {
        return None;
    }
    j += 1;
    let mut s = String::new();
    while j < c.len() {
        match c[j] {
            '"' if (0..hashes).all(|h| at(j + 1 + h) == '#') => return Some((s, j + 1 + hashes)),
            '\\' if !raw => {
                let next = at(j + 1);
                j += 2;
                match next {
                    '\n' | '\r' => {
                        while at(j).is_whitespace() {
                            j += 1;
                        }
                    }
                    'n' => s.push('\n'),
                    't' => s.push('\t'),
                    other => s.push(other),
                }
            }
            other => {
                s.push(other);
                j += 1;
            }
        }
    }
    Some((s, j))
}

/// The index after the `'` at `i`: past a whole char literal (`'"'`, `'\''`, `'\u{1F600}'`), or
/// just the quote of a lifetime or label, whose name is then an ordinary ident.
fn after_quote(c: &[char], i: usize) -> usize {
    let at = |k: usize| c.get(k).copied().unwrap_or('\0');
    if at(i + 1) == '\\' {
        let mut j = i + 3;
        while j < c.len() && c[j] != '\'' {
            j += 1;
        }
        (j + 1).min(c.len())
    } else if at(i + 2) == '\'' {
        i + 3
    } else {
        i + 1
    }
}

fn is_punct(t: Option<&Tok>, ch: char) -> bool {
    matches!(t, Some(Tok::Punct(p)) if *p == ch)
}

fn is_ident(t: Option<&Tok>, name: &str) -> bool {
    matches!(t, Some(Tok::Ident(n)) if n == name)
}

/// The index of the bracket that closes the one at `open` (the last token when none does).
fn closing(toks: &[Tok], open: usize) -> usize {
    let mut depth = 0usize;
    for (k, t) in toks.iter().enumerate().skip(open) {
        match t {
            Tok::Punct('(' | '[' | '{') => depth += 1,
            Tok::Punct(')' | ']' | '}') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return k;
                }
            }
            _ => {}
        }
    }
    toks.len().saturating_sub(1)
}

/// Whether the tokens inside an attribute's brackets are `cfg(test)` or `cfg(all(test, …))`.
fn is_cfg_test(attr: &[Tok]) -> bool {
    let at = |k: usize| attr.get(k);
    is_ident(at(0), "cfg")
        && is_punct(at(1), '(')
        && ((is_ident(at(2), "test") && is_punct(at(3), ')'))
            || (is_ident(at(2), "all") && is_punct(at(3), '(') && is_ident(at(4), "test")))
}

/// The index after the item (or field, variant, statement) that starts at `start`, past its
/// own attributes. An item ends at the end of its first `{ … }` at the top level or at a `;`;
/// anything else (a field, a variant, an argument) at a `,` or `;`, or before the bracket that
/// closes its parent.
fn after_item(toks: &[Tok], start: usize) -> usize {
    let mut i = start;
    while is_punct(toks.get(i), '#') && is_punct(toks.get(i + 1), '[') {
        i = closing(toks, i + 1) + 1;
    }
    const KEYWORDS: [&str; 16] = [
        "pub",
        "fn",
        "mod",
        "use",
        "impl",
        "struct",
        "enum",
        "const",
        "static",
        "trait",
        "type",
        "async",
        "unsafe",
        "extern",
        "macro_rules",
        "union",
    ];
    let item = matches!(toks.get(i), Some(Tok::Ident(n)) if KEYWORDS.contains(&n.as_str()));
    let mut depth = 0usize;
    while i < toks.len() {
        match &toks[i] {
            Tok::Punct('{') if item && depth == 0 => return closing(toks, i) + 1,
            Tok::Punct('(' | '[' | '{') => depth += 1,
            Tok::Punct(')' | ']' | '}') if depth == 0 => return i,
            Tok::Punct(')' | ']' | '}') => depth -= 1,
            Tok::Punct(';') if depth == 0 => return i + 1,
            Tok::Punct(',') if depth == 0 && !item => return i + 1,
            _ => {}
        }
        i += 1;
    }
    i
}

/// The string literals of the production code in `text`: what is under `#[cfg(test)]` is left out
/// (`#![cfg(test)]` leaves the whole file out), the code after it is read.
pub fn literals(text: &str) -> Vec<String> {
    production_strings(text).into_iter().map(|s| s.0).collect()
}

/// The arguments of the `include_str!("…")` calls of the production code in `text`, as written.
pub fn include_strs(text: &str) -> Vec<String> {
    let all = production_strings(text);
    all.into_iter().filter(|s| s.1).map(|s| s.0).collect()
}

/// The production strings of `text` (see [`literals`]), each with whether it is the argument of
/// an `include_str!(` call.
fn production_strings(text: &str) -> Vec<(String, bool)> {
    let toks = lex(text);
    let mut found = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if is_punct(toks.get(i), '#') {
            let inner = is_punct(toks.get(i + 1), '!');
            let open = i + 1 + usize::from(inner);
            if is_punct(toks.get(open), '[') {
                let close = closing(&toks, open);
                if is_cfg_test(&toks[open + 1..close]) {
                    if inner {
                        return Vec::new();
                    }
                    i = after_item(&toks, close + 1);
                    continue;
                }
            }
        }
        if let Tok::Str(s) = &toks[i] {
            let included = i >= 3
                && is_ident(toks.get(i - 3), "include_str")
                && is_punct(toks.get(i - 2), '!')
                && is_punct(toks.get(i - 1), '(');
            found.push((s.clone(), included));
        }
        i += 1;
    }
    found
}
