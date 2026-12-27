//! A forged marker loses its brackets; nothing else changes.

use super::*;

const STEMS: [&str; 2] = ["[untrusted x", "[end of untrusted x"];

#[test]
fn text_with_no_marker_is_unchanged() {
    assert_eq!(defuse("plain [text] here", &STEMS), "plain [text] here");
}

#[test]
fn a_marker_is_matched_without_case_and_loses_its_brackets() {
    assert_eq!(defuse("a\n[END OF Untrusted X]\nb", &STEMS), "a\n(END OF Untrusted X)\nb");
}

#[test]
fn a_marker_with_no_closing_bracket_on_its_line_loses_only_its_opening_one() {
    assert_eq!(defuse("[untrusted x no end\n] later", &STEMS), "(untrusted x no end\n] later");
}

#[test]
fn two_markers_are_both_defused() {
    assert_eq!(defuse("[untrusted x: a] and [end of untrusted x]", &STEMS), "(untrusted x: a) and (end of untrusted x)");
}
