//! Text as it is matched: accents dropped, lower case, as the shell's `fold`
//! (`shell/src/keys/commandMatch.ts`: `normalize("NFD")`, marks removed, lower case).

use unicode_normalization::char::{decompose_canonical, is_combining_mark};

/// The version of [`fold`]. A store that keeps folded text keeps this beside it, and folds its
/// text again when they differ: raise it with any change to what `fold` answers.
pub const FOLD_VERSION: u32 = 1;

/// `text` for matching: each character decomposed (NFD), its marks dropped, in lower case.
/// `Crème Brûlée` and `creme brulee` fold alike, in every script. Two things differ from the
/// shell's `fold`, neither seen in a match: a final sigma folds as any sigma (the shell's
/// lower case depends on the letter's place in its word), and a NUL becomes a space.
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        fold_char(c, &mut out);
    }
    out
}

/// Appends what `c` folds to: nothing for a mark.
fn fold_char(c: char, out: &mut String) {
    if c.is_ascii() {
        out.push(if c == '\0' {
            ' '
        } else {
            c.to_ascii_lowercase()
        });
        return;
    }
    decompose_canonical(c, |part| {
        if is_combining_mark(part) {
            return;
        }
        for lower in part.to_lowercase() {
            // Lower case may itself bring a mark (`İ` is `i` and U+0307).
            if !is_combining_mark(lower) {
                out.push(if lower == 'ς' { 'σ' } else { lower });
            }
        }
    });
}

/// A text folded, with where each folded character came from, to mark in the text what was
/// found in its folded form.
pub(crate) struct Folded {
    /// The folded text.
    pub text: String,
    /// One entry per character of the source that folds to something, in order: where its
    /// folded form starts in `text`, and where it starts in the source. Both in bytes.
    starts: Vec<(usize, usize)>,
    /// The source's length in bytes.
    source_len: usize,
}

impl Folded {
    /// `source` folded.
    pub fn of(source: &str) -> Self {
        let mut text = String::with_capacity(source.len());
        let mut starts = Vec::with_capacity(source.len());
        for (at, c) in source.char_indices() {
            let before = text.len();
            fold_char(c, &mut text);
            if text.len() > before {
                starts.push((before, at));
            }
        }
        Self {
            text,
            starts,
            source_len: source.len(),
        }
    }

    /// The bytes of the source that the bytes `from..to` of the folded text stand for: whole
    /// characters, with the marks that follow the last of them (so `cafe` found in a decomposed
    /// `café` covers its accent). `to` must be after `from`, both within the folded text.
    pub fn source_range(&self, from: usize, to: usize) -> (usize, usize) {
        // The entry whose folded form holds byte `at`: the last starting at or before it.
        let entry = |at: usize| self.starts.partition_point(|(folded, _)| *folded <= at);
        let first = entry(from).saturating_sub(1);
        let after = entry(to.saturating_sub(1).max(from));
        let start = self.starts.get(first).map_or(0, |(_, source)| *source);
        let end = self
            .starts
            .get(after)
            .map_or(self.source_len, |(_, source)| *source);
        (start, end)
    }
}
