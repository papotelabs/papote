//! The hunks of a line diff: what is kept, added, removed and replaced, and when it gives up.

use super::*;

const MANY: usize = 1_000;

#[test]
fn identical_texts_have_no_hunk() {
    assert_eq!(hunks("a\nb\n", "a\nb\n", MANY), Some(vec![]));
    assert_eq!(hunks("", "", MANY), Some(vec![]));
}

#[test]
fn lines_added_are_one_hunk_with_nothing_removed() {
    assert_eq!(hunks("a\nd\n", "a\nb\nc\nd\n", MANY), Some(vec![(1, 1, 1, 3)]));
    assert_eq!(hunks("", "a\nb\n", MANY), Some(vec![(0, 0, 0, 2)]));
}

#[test]
fn lines_removed_are_one_hunk_with_nothing_added() {
    assert_eq!(hunks("a\nb\nc\nd\n", "a\nd\n", MANY), Some(vec![(1, 3, 1, 1)]));
    assert_eq!(hunks("a\nb\n", "", MANY), Some(vec![(0, 2, 0, 0)]));
}

#[test]
fn a_line_replaced_is_one_hunk_of_both_sides() {
    assert_eq!(hunks("a\nb\nc\n", "a\nx\nc\n", MANY), Some(vec![(1, 2, 1, 2)]));
}

#[test]
fn the_head_and_the_tail_keep_their_absolute_indices() {
    let old = "h1\nh2\nold\nt1\nt2\n";
    let new = "h1\nh2\nnew1\nnew2\nt1\nt2\n";
    assert_eq!(hunks(old, new, MANY), Some(vec![(2, 3, 2, 4)]));
}

#[test]
fn two_far_apart_edits_stay_two_hunks() {
    let middle = "k\n".repeat(50);
    let old = format!("a\n{middle}b\n");
    let new = format!("x\n{middle}y\n");
    assert_eq!(hunks(&old, &new, MANY), Some(vec![(0, 1, 0, 1), (51, 52, 51, 52)]));
}

#[test]
fn the_last_line_without_its_newline_is_another_line() {
    assert_eq!(hunks("a\nb", "a\nb\n", MANY), Some(vec![(1, 2, 1, 2)]));
}

#[test]
fn past_the_limit_it_gives_up() {
    let old: String = (0..10).map(|i| format!("old{i}\n")).collect();
    let new: String = (0..10).map(|i| format!("new{i}\n")).collect();
    assert_eq!(hunks(&old, &new, 5), None);
    assert_eq!(hunks(&old, &new, 20), Some(vec![(0, 10, 0, 10)]));
}

#[test]
fn lines_keep_their_newline() {
    assert_eq!(lines("a\nb"), ["a\n", "b"]);
    assert!(lines("").is_empty());
}
