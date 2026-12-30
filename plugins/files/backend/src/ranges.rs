//! The matches of one line as ranges, for the highlight of the Files tab's Search side (wiki:
//! Files search redesign, slice 2): each line of `search.file` carries `ranges: [from, to][]`,
//! in UTF-16 columns of the text it sends, `from` inclusive and `to` exclusive, in order and not
//! overlapping, as `ui-list-item`'s `marks` reads them. The agent's `files.search` never sends them.
//!
//! The ranges come from the same [`Regex`] that found the line, over the same text: the line
//! without its ending (`\r\n` too), a line that is not UTF-8 read as Latin-1
//! ([`crate::workspace::line_text`]). A line sent cut ([`crate::workspace::clip`]) keeps the
//! ranges that start before the cut, ended at it (never over its ellipsis). An empty match (`^`,
//! `a*`) has no range; a line of very many matches has its first [`MAX_RANGES`].

use crate::find::utf16_columns;
use regex::Regex;

/// Ranges of one line at most: past them a line is highlighted in its first matches only, and
/// a line of `a` searched for `a` costs no more than this.
pub const MAX_RANGES: usize = 100;

/// The non-empty matches of `re` in `text` that start before byte `cut` (where the text sent
/// ends, a character boundary), ended at `cut`, as UTF-16 columns; at most [`MAX_RANGES`].
pub fn ranges(re: &Regex, text: &str, cut: usize) -> Vec<(usize, usize)> {
    let cut = cut.min(text.len());
    let bytes: Vec<(usize, usize)> = re
        .find_iter(text)
        .take_while(|m| m.start() < cut)
        .filter(|m| m.start() < m.end())
        .take(MAX_RANGES)
        .map(|m| (m.start(), m.end().min(cut)))
        .collect();
    utf16_columns(text, bytes)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::{MAX_RANGES, ranges};
    use regex::Regex;

    fn re(p: &str) -> Regex {
        Regex::new(p).unwrap()
    }

    #[test]
    fn plain_matches_are_utf16_columns() {
        assert_eq!(ranges(&re("ab"), "xabyab", 6), vec![(1, 3), (4, 6)]);
        // é is one UTF-16 unit and two bytes; 😀 two units and four bytes.
        assert_eq!(ranges(&re("ab"), "é😀ab", 99), vec![(3, 5)]);
        assert_eq!(ranges(&re("😀"), "a😀b😀", 99), vec![(1, 3), (4, 6)]);
    }

    #[test]
    fn empty_matches_have_no_range() {
        assert!(ranges(&re("^"), "abc", 3).is_empty());
        assert_eq!(ranges(&re("b*"), "abba", 4), vec![(1, 3)]);
        assert!(ranges(&re("x*"), "", 0).is_empty());
    }

    #[test]
    fn a_cut_line_keeps_what_starts_before_the_cut() {
        // Cut at 5: "ab ab" is sent; the second match ends at the cut, the third is dropped.
        assert_eq!(ranges(&re("ab+"), "ab abbb ab", 5), vec![(0, 2), (3, 5)]);
        assert!(ranges(&re("z"), "abcz", 3).is_empty());
        // A cut past the end is the end.
        assert_eq!(ranges(&re("c"), "abc", 99), vec![(2, 3)]);
    }

    #[test]
    fn very_many_matches_are_bounded() {
        let line = "a".repeat(10_000);
        let found = ranges(&re("a"), &line, line.len());
        assert_eq!(found.len(), MAX_RANGES);
        assert_eq!(found[MAX_RANGES - 1], (MAX_RANGES - 1, MAX_RANGES));
    }
}
