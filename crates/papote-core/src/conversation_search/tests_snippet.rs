// A failing unwrap is a failing test.
#![allow(clippy::unwrap_used)]

//! Where an excerpt is cut: between drawn characters (grapheme clusters), within its bound,
//! always holding the match.

use super::tests::{marked, query};
use super::{SNIPPET_MAX_CHARS, fold, snippet_of};

#[test]
fn a_flag_or_an_emoji_sequence_is_never_cut_in_two() {
    let xs = "x".repeat(139);
    // The bound falls between a flag's two halves: the excerpt ends before the flag.
    let s = snippet_of(&format!("{xs}🇫🇷 tail"), &query("x")).unwrap();
    assert_eq!(s.text, format!("{xs}…"));
    // The same at the start, before the match.
    let ys = "y".repeat(47);
    let s = snippet_of(&format!("🇫🇷{ys}needle"), &query("needle")).unwrap();
    assert_eq!(s.text, format!("…{ys}needle"));
    // A family joined by ZWJ, at either edge.
    let family = "👨\u{200D}👩\u{200D}👧";
    let s = snippet_of(&format!("{family}{ys}needle"), &query("needle")).unwrap();
    assert_eq!(s.text, format!("…{ys}needle"));
    let s = snippet_of(&format!("{xs}{family} tail"), &query("x")).unwrap();
    assert_eq!(s.text, format!("{xs}…"));
}

#[test]
fn a_matched_letter_with_more_marks_than_the_excerpt_stays_in_it() {
    let marks = "\u{301}".repeat(140);
    let s = snippet_of(&format!("prefix a{marks} tail"), &query("a")).unwrap();
    // Cut where the bound falls, inside the letter's marks, rather than before the letter.
    let kept = &marks[..2 * (SNIPPET_MAX_CHARS - "prefix a".len())];
    assert_eq!(s.text, format!("prefix a{kept}…"));
    assert_eq!(s.start, 7);
    assert_eq!(marked(&s), format!("a{kept}"));
}

#[test]
fn every_excerpt_keeps_its_bound_and_its_match() {
    let marks = "\u{301}".repeat(300);
    let family = "👨\u{200D}👩\u{200D}👧";
    let around = [
        String::new(),
        " ".into(),
        "word ".repeat(40),
        "w".repeat(300),
        marks.clone(),
        format!("x{marks}"),
        "🇫🇷".repeat(80),
        format!("{family} ").repeat(30),
        family.repeat(60),
        // Hangul leading consonants: one grapheme however many.
        "\u{1100}".repeat(300),
    ];
    let needles = [
        "needle".to_owned(),
        format!("needle{marks}"),
        "ne\u{301}edle".to_owned(),
    ];
    for before in &around {
        for after in &around {
            for needle in &needles {
                let text = format!("{before}{needle}{after}");
                let s = snippet_of(&text, &query("needle")).unwrap();
                let body = s.text.trim_start_matches('…').trim_end_matches('…');
                let case = format!("{before:.12?} + {needle:.12?} + {after:.12?}");
                assert!(body.chars().count() <= SNIPPET_MAX_CHARS, "{case}");
                assert!(s.start < s.end, "{case}");
                // On characters, as JavaScript reads them: `marked` refuses half a pair.
                let shown = fold(&marked(&s));
                assert!(
                    !shown.is_empty() && "needle".starts_with(&shown),
                    "{case}: {shown:?}"
                );
            }
        }
    }
}
