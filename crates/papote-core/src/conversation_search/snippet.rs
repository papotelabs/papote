//! The excerpt of a matching message a hit shows, with where the match stands in it.

use super::HitSnippet;
use super::fold::Folded;
use super::query::SearchQuery;
use unicode_segmentation::UnicodeSegmentation;

/// The most characters of a message an excerpt holds, its `…` apart.
pub const SNIPPET_MAX_CHARS: usize = 140;

/// The most characters kept before the match, so it shows in a row one line high.
const LEAD_CHARS: usize = 48;

/// The excerpt of `text` (a message's searchable text) around its first match of `query`: the
/// whole query as typed where the text holds it, else the first of its words found. On one
/// line (each run of white space made a space), at most [`SNIPPET_MAX_CHARS`] characters, cut
/// between words where it can and between drawn characters (grapheme clusters) unless one is
/// longer than the excerpt, with `…` on each side that goes on. It always holds the match, or
/// its start when the match is longer than the excerpt. `None` when no word of the query is in
/// `text`.
pub fn snippet_of(text: &str, query: &SearchQuery) -> Option<HitSnippet> {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let folded = Folded::of(&line);
    let (from, to) = first_match(&folded.text, query)?;
    let (start, end) = folded.source_range(from, to);
    Some(cut(&line, start, end))
}

/// Where the match to mark stands in `folded`, in bytes.
fn first_match(folded: &str, query: &SearchQuery) -> Option<(usize, usize)> {
    if let Some(at) = folded.find(query.phrase()) {
        return Some((at, at + query.phrase().len()));
    }
    query
        .words()
        .iter()
        .filter_map(|w| folded.find(w.as_str()).map(|at| (at, at + w.len())))
        // The earliest; of two starting together, the longer.
        .min_by_key(|(at, to)| (*at, usize::MAX - *to))
}

/// Where a line may be cut without breaking what is drawn: the byte index of each of its
/// extended grapheme clusters (UAX #29: a letter and its marks, a flag's two halves, an emoji
/// sequence joined by ZWJ), then its end. Ascending, from 0.
struct Bounds(Vec<usize>);

impl Bounds {
    fn of(line: &str) -> Self {
        let mut at: Vec<usize> = line.grapheme_indices(true).map(|(i, _)| i).collect();
        at.push(line.len());
        Self(at)
    }

    /// The last boundary at or before `at`.
    fn floor(&self, at: usize) -> usize {
        let after = self.0.partition_point(|b| *b <= at);
        after
            .checked_sub(1)
            .and_then(|i| self.0.get(i))
            .copied()
            .unwrap_or(0)
    }

    /// The first boundary at or after `at`.
    fn ceil(&self, at: usize) -> usize {
        let i = self.0.partition_point(|b| *b < at);
        self.0.get(i).copied().unwrap_or(at)
    }
}

/// The byte index `chars` characters after `from` in `line`, or its end.
fn forward(line: &str, from: usize, chars: usize) -> usize {
    line[from..]
        .char_indices()
        .nth(chars)
        .map_or(line.len(), |(i, _)| from + i)
}

/// The excerpt of `line` around its bytes `start..end` (`start` before `end`, both on
/// characters). Each edge falls on a grapheme boundary when one is near enough to keep the
/// bound and the match; else on the character where the bound falls.
fn cut(line: &str, start: usize, end: usize) -> HitSnippet {
    let bounds = Bounds::of(line);
    // The match from the start of the drawn character it begins in, when that is near.
    let drawn = bounds.floor(start);
    let start = if line[drawn..start].chars().count() <= LEAD_CHARS {
        drawn
    } else {
        start
    };
    // Where it begins: the line's start when near, else some words before the match. At most
    // LEAD_CHARS before the match, so the bound always leaves room for it.
    let lead = line[..start]
        .char_indices()
        .rev()
        .nth(LEAD_CHARS - 1)
        .map(|(i, _)| i);
    let begin = match lead {
        None | Some(0) => 0,
        Some(back) => {
            let after = line[back..start]
                .find(' ')
                .map_or(back, |space| back + space + 1);
            bounds.ceil(after).min(start)
        }
    };
    // Where it ends: after whole words when the line goes on, never inside the match when the
    // match fits, never past the bound, and always after the match's start.
    let most = forward(line, begin, SNIPPET_MAX_CHARS);
    let finish = if most >= line.len() {
        line.len()
    } else {
        let wanted = if most > end {
            line[end..most].rfind(' ').map_or(most, |space| end + space)
        } else {
            most
        };
        let at = bounds.floor(wanted);
        // A drawn character from the match's start past the bound: cut where the bound falls.
        if at > start { at } else { most }
    };
    // The match as the excerpt holds it: to the end of its last drawn character when it fits.
    let whole = bounds.ceil(end);
    let end = if whole <= finish {
        whole
    } else {
        end.min(finish)
    };
    let units = |s: &str| u32::try_from(s.encode_utf16().count()).unwrap_or(u32::MAX);
    let mut text = String::with_capacity(finish - begin + 8);
    if begin > 0 {
        text.push('…');
    }
    let before = units(&text) + units(&line[begin..start]);
    text.push_str(&line[begin..finish]);
    if finish < line.len() {
        text.push('…');
    }
    HitSnippet::new(text, before, before + units(&line[start..end]))
}
