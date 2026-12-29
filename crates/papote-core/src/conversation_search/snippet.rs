//! The excerpt of a matching message a hit shows, with where the match stands in it.

use super::HitSnippet;
use super::fold::Folded;
use super::query::SearchQuery;
use unicode_normalization::char::is_combining_mark;

/// The most characters of a message an excerpt holds, its `…` apart.
pub const SNIPPET_MAX_CHARS: usize = 140;

/// The most characters kept before the match, so it shows in a row one line high.
const LEAD_CHARS: usize = 48;

/// The excerpt of `text` (a message's searchable text) around its first match of `query`: the
/// whole query as typed where the text holds it, else the first of its words found. On one
/// line (each run of white space made a space), at most [`SNIPPET_MAX_CHARS`] characters, cut
/// between words where it can and never inside a drawn character unless it is longer than the
/// excerpt, with `…` on each side that goes on. `None` when no word of the query is in `text`.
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

/// Whether `c` belongs to the character before it: cutting before it would break what is drawn.
fn clings(c: char) -> bool {
    is_combining_mark(c)
        || c == '\u{200D}'
        || ('\u{FE00}'..='\u{FE0F}').contains(&c)
        || ('\u{1F3FB}'..='\u{1F3FF}').contains(&c)
}

/// Whether a cut at byte `at` of `line` breaks no drawn character: what follows does not
/// cling to what comes before.
fn clean_cut(line: &str, at: usize) -> bool {
    !line[..at].ends_with('\u{200D}') && !line[at..].chars().next().is_some_and(clings)
}

/// `at` moved forward, up to `limit`, until a cut there breaks no drawn character.
fn settle(line: &str, mut at: usize, limit: usize) -> usize {
    while at < limit && !clean_cut(line, at) {
        at += line[at..].chars().next().map_or(1, char::len_utf8);
    }
    at
}

/// `at` moved back, staying after `floor`, until a cut there breaks no drawn character: the
/// excerpt then ends before the character it would split, never past its bound. `at` itself
/// when that character starts at `floor` or before (a letter followed by more marks than the
/// excerpt holds): it is cut where the bound falls, its letter kept with the marks that fit.
fn settle_back(line: &str, at: usize, floor: usize) -> usize {
    let mut back = at;
    while back > floor && !clean_cut(line, back) {
        back = line[..back]
            .char_indices()
            .next_back()
            .map_or(0, |(i, _)| i);
    }
    if back > floor { back } else { at }
}

/// The byte index `chars` characters after `from` in `line`, or its end.
fn forward(line: &str, from: usize, chars: usize) -> usize {
    line[from..]
        .char_indices()
        .nth(chars)
        .map_or(line.len(), |(i, _)| from + i)
}

/// The excerpt of `line` around its bytes `start..end`.
fn cut(line: &str, start: usize, end: usize) -> HitSnippet {
    // Where it begins: the line's start when near, else some words before the match.
    let lead = line[..start]
        .char_indices()
        .rev()
        .nth(LEAD_CHARS - 1)
        .map(|(i, _)| i);
    let begin = match lead {
        None | Some(0) => 0,
        Some(back) => match line[back..start].find(' ') {
            Some(space) => back + space + 1,
            None => settle(line, back, start),
        },
    };
    // Where it ends: after whole words when the line goes on, never inside the match when the
    // match fits, and never past the bound, however long a run of marks.
    let most = forward(line, begin, SNIPPET_MAX_CHARS);
    let finish = if most >= line.len() {
        line.len()
    } else if most <= end {
        settle_back(line, most, begin)
    } else {
        match line[end..most].rfind(' ') {
            Some(space) => end + space,
            None => settle_back(line, most, begin),
        }
    };
    // The match as the excerpt holds it: cut where the excerpt ends.
    let start = start.min(finish);
    let end = end.clamp(start, finish);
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
