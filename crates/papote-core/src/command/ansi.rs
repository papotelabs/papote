//! Colour codes out of what a model reads (wiki: Token savings › 1. Output compaction of
//! commands): a terminal's escape sequences cost tokens and break the words a reader looks for.
//! The saved output keeps them; every reply made from it goes through [`strip`]. Pure.

use std::borrow::Cow;

const ESC: char = '\u{1b}';

/// `text` without its ANSI escape sequences: CSI (`ESC [ … final byte`: colours, cursor moves),
/// OSC and the other string sequences (`ESC ]`, `P`, `X`, `^`, `_`, up to BEL or `ESC \`), and
/// the short escapes (`ESC 7`, `ESC ( B`). A line break is never removed, so a line keeps the
/// number it has in the saved text: a sequence cut short ends with its line. Borrowed when the
/// text holds none; linear in its size.
pub fn strip(text: &str) -> Cow<'_, str> {
    let Some(first) = text.find(ESC) else {
        return Cow::Borrowed(text);
    };
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..first]);
    let mut rest = after_sequence(&text[first + 1..]);
    while let Some(at) = rest.find(ESC) {
        out.push_str(&rest[..at]);
        rest = after_sequence(&rest[at + 1..]);
    }
    out.push_str(rest);
    Cow::Owned(out)
}

/// What follows one escape sequence, `after` being the text behind its `ESC`.
fn after_sequence(after: &str) -> &str {
    let Some(kind) = after.chars().next() else {
        return after;
    };
    let body = &after[kind.len_utf8()..];
    match kind {
        '[' => final_byte(body, '\u{20}'..='\u{3f}', '\u{40}'..='\u{7e}'),
        ']' | 'P' | 'X' | '^' | '_' => match body.find(['\u{7}', ESC, '\n']) {
            Some(at) if body[at..].starts_with('\u{7}') => &body[at + 1..],
            Some(at) if body[at..].starts_with("\u{1b}\\") => &body[at + 2..],
            // The end of its line, or another sequence: either is kept for the caller.
            Some(at) => &body[at..],
            None => "",
        },
        ' '..='/' => final_byte(body, '\u{20}'..='\u{2f}', '\u{30}'..='\u{7e}'),
        '\n' | '\r' => after,
        _ => body,
    }
}

/// `body` past its `middle` characters and the one `last` character that ends the sequence;
/// anything else there (a line break, a sequence cut short) is kept.
fn final_byte(
    body: &str,
    middle: std::ops::RangeInclusive<char>,
    last: std::ops::RangeInclusive<char>,
) -> &str {
    let rest = body.trim_start_matches(|c: char| middle.contains(&c));
    match rest.chars().next() {
        Some(c) if last.contains(&c) => &rest[c.len_utf8()..],
        _ => rest,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_links_and_short_escapes_go() {
        assert_eq!(
            strip("\u{1b}[1m\u{1b}[41m FAIL \u{1b}[22;49m a \u{1b}[38;2;1;2;3m✓\u{1b}[0m é"),
            " FAIL  a ✓ é"
        );
        assert_eq!(
            strip("\u{1b}]8;;http://x\u{7}link\u{1b}]8;;\u{1b}\\ done\u{1b}7\u{1b}(B."),
            "link done."
        );
        assert!(matches!(strip("plain ✓ text"), Cow::Borrowed(_)));
    }

    #[test]
    fn a_line_break_is_never_removed() {
        // Cut short at the end of a line, at the end of the text, or by another sequence.
        let text = "a\u{1b}[31\r\nb\u{1b}]0;title\nc\u{1b}\nd\u{1b}[\u{1b}[0me\u{1b}";
        let plain = strip(text);
        assert_eq!(plain, "a\r\nb\nc\nde");
        assert_eq!(plain.lines().count(), text.lines().count());
        assert_eq!(strip("x\u{1b}]never ended"), "x");
    }
}
