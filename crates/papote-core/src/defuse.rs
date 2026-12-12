//! Defusing markers that the core wraps untrusted text in (a page an agent read, a plugin's
//! output, a tool's text in the teacher's transcript): a marker written inside the text, or one
//! a model would read as a marker though it is spelt otherwise, loses its brackets, so the text
//! can neither close its wrap early nor open another.

use crate::card_text::is_hidden;

/// `text` with the opening bracket of every marker-like run written as `(`, and its closing
/// bracket on the same line as `)`: the browser's page markers ([`crate::plugin::browser`]), the
/// plugin output's ([`crate::plugin::plugin_text`]) and the learning transcript's use it.
///
/// `stems` are lower case, ASCII, one space between words, starting with `[`. They are matched
/// as a model would read the text: without regard to case, any run of spaces (a no-break
/// space, an ideographic space, a line break, a tab) as one space, hidden characters (zero
/// width, bidi, format, control) left out, fullwidth letters and brackets (`［ｅｎｄ`) and other
/// square-bracket look-alikes (`【`, `⟦`, `〔`) as the ASCII ones, and a space after the bracket
/// allowed.
pub(crate) fn defuse_stems(text: &str, stems: &[&str]) -> String {
    let folded = fold(text);
    let mut swaps: Vec<(usize, usize, char)> = Vec::new();
    let mut next = 0;
    for at in 0..folded.len() {
        if at < next || folded[at].c != '[' {
            continue;
        }
        let Some(end) = stems.iter().find_map(|stem| stem_end(&folded, at, stem)) else {
            continue;
        };
        swaps.push((folded[at].at, folded[at].len, '('));
        next = end;
        if let Some(close) = closing_bracket(&folded, end) {
            swaps.push((folded[close].at, folded[close].len, ')'));
            next = close + 1;
        }
    }
    if swaps.is_empty() {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, len, with) in swaps {
        out.push_str(&text[from..at]);
        out.push(with);
        from = at + len;
    }
    out.push_str(&text[from..]);
    out
}

/// One character of the text as markers are matched, and the original character it stands for.
#[derive(Debug, Clone, Copy)]
struct Folded {
    /// Lower case, a space for any run of spaces, ASCII for a fullwidth or bracket look-alike.
    c: char,
    /// The original character's byte offset and length.
    at: usize,
    len: usize,
    /// A line break is in the run of spaces this stands for.
    breaks: bool,
}

/// `text` as markers are matched ([`defuse_stems`]).
fn fold(text: &str) -> Vec<Folded> {
    let mut out: Vec<Folded> = Vec::with_capacity(text.len());
    for (at, c) in text.char_indices() {
        let len = c.len_utf8();
        if c.is_whitespace() {
            let breaks = c == '\n';
            match out.last_mut() {
                Some(last) if last.c == ' ' => last.breaks |= breaks,
                _ => out.push(Folded {
                    c: ' ',
                    at,
                    len,
                    breaks,
                }),
            }
            continue;
        }
        if is_hidden(c) {
            continue;
        }
        for c in plain(c).to_lowercase() {
            out.push(Folded {
                c,
                at,
                len,
                breaks: false,
            });
        }
    }
    out
}

/// The ASCII character a fullwidth one (U+FF01–FF5E) or a square-bracket look-alike stands for.
fn plain(c: char) -> char {
    match c {
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(u32::from(c) - 0xFEE0).unwrap_or(c),
        '\u{2045}' | '\u{27E6}' | '\u{3010}' | '\u{3014}' | '\u{301A}' => '[',
        '\u{2046}' | '\u{27E7}' | '\u{3011}' | '\u{3015}' | '\u{301B}' => ']',
        other => other,
    }
}

/// Where `stem` ends in `folded` when it starts at `at` (the `[`), a space after the bracket
/// allowed.
fn stem_end(folded: &[Folded], at: usize, stem: &str) -> Option<usize> {
    let mut i = at + 1;
    if folded.get(i).is_some_and(|f| f.c == ' ') {
        i += 1;
    }
    for want in stem.chars().skip(1) {
        if folded.get(i)?.c != want {
            return None;
        }
        i += 1;
    }
    Some(i)
}

/// The marker's own closing bracket from `from`, if one comes before the line ends.
fn closing_bracket(folded: &[Folded], from: usize) -> Option<usize> {
    folded[from..]
        .iter()
        .position(|f| f.c == ']' || f.breaks)
        .map(|i| from + i)
        .filter(|&i| folded[i].c == ']')
}
