//! Tests of [`super::log::trim_log`].

use super::log::trim_log;
use super::vitest_tests::failing_run;

const READER: &str = "papote.read_output out_1";

#[test]
fn failure_lines_come_before_the_lines_that_only_hold_a_word() {
    let text = "ok\n\u{1b}[90mstderr | a.test.ts > logs errors\u{1b}[39m\nError: boom\n\
                \u{1b}[1m\u{1b}[31merror[E0308]\u{1b}[0m: mismatched\nok\nthread 'x' panicked at a.rs:1\n\
                test a ... FAILED\nsrc/a.ts(1,2): error TS2322: no\nTraceback (most recent call last):\n\
                FAIL  a.test.ts > a\nAssertionError: expected 1 to be 2\n  --- FAIL: TestA (0.00s)\n\
                error: could not compile\nFailed to cache\nall good\n";
    assert_eq!(
        trim_log(text, 100, 7_500, READER),
        "9 failure lines and 3 lines that only hold an error word of 15 lines\n\
         4: error[E0308]: mismatched\n6: thread 'x' panicked at a.rs:1\n7: test a ... FAILED\n\
         8: src/a.ts(1,2): error TS2322: no\n9: Traceback (most recent call last):\n\
         10: FAIL  a.test.ts > a\n11: AssertionError: expected 1 to be 2\n\
         12: --- FAIL: TestA (0.00s)\n13: error: could not compile\n\
         Lines that only hold an error word:\n2: stderr | a.test.ts > logs errors\n\
         3: Error: boom\n14: Failed to cache"
    );
    assert_eq!(
        trim_log("all good\n", 10, 7_500, READER),
        "No error lines found in 1 line."
    );
}

#[test]
fn identical_lines_are_joined_and_the_maximum_holds() {
    let noise = "Error: Not implemented: window.alert\n".repeat(500);
    let text = format!("{noise}error: one\nok\nerror: two\n{noise}error: one\nerror: three\n");
    assert_eq!(
        trim_log(&text, 3, 7_500, READER),
        "4 failure lines and 1,000 lines that only hold an error word of 1,005 lines; 1,000 \
         left out\n501 (×2): error: one\n503: error: two\n1005: error: three"
    );
    assert_eq!(
        trim_log(&text, 4, 7_500, READER),
        "4 failure lines and 1,000 lines that only hold an error word of 1,005 lines\n\
         501 (×2): error: one\n503: error: two\n1005: error: three\n\
         Lines that only hold an error word:\n1 (×1000): Error: Not implemented: window.alert"
    );
}

#[test]
fn a_result_stays_within_its_characters_whatever_the_lines() {
    let long = "x".repeat(4 * 1024 * 1024);
    let log = format!("{long}\nerror: {long}\nerror: one\nfail: {long}\r\nerror: é{long}");
    let trimmed = trim_log(&log, 100, 2_000, READER);
    assert!(trimmed.chars().count() < 2_100, "{}", trimmed.len());
    assert!(
        trimmed.starts_with(
            "3 failure lines and 1 line that only holds an error word of 5 lines\n2: error: xxx"
        ),
        "{}",
        &trimmed[..200]
    );
    assert!(trimmed.contains("[… line cut]\n3: error: one\n5: error: éxxx"));
    assert!(trimmed.contains("\nLines that only hold an error word:\n4: fail: xxx"));
    // Past the characters, the rest is counted.
    let trimmed = trim_log(&log, 100, 900, READER);
    assert!(trimmed.chars().count() < 1_000 && trimmed.contains("of 5 lines; 1 left out\n"));
    let many: String = (0..5_000).map(|i| format!("error: number {i}\n")).collect();
    let trimmed = trim_log(&many, 1_000, 7_500, READER);
    assert!(trimmed.chars().count() <= 7_600, "{}", trimmed.len());
    assert!(
        trimmed.starts_with("5,000 failure lines of 5,000 lines; 4,"),
        "{}",
        &trimmed[..80]
    );
}

#[test]
fn a_failing_vitest_log_gives_its_distinct_errors() {
    let trimmed = trim_log(&failing_run(), 100, 7_500, "the file");
    assert!(
        trimmed.starts_with(
            "Vitest's failures, of 49 lines\nVitest v5.1.2: 1 of 2 test files failed · 5 of 10 \
             tests failed · 227ms\n2 distinct errors, most shared first:\n1. 4 tests: \
             AssertionError: expected [ 'id', 'me' ] to deeply equal [ 'me', 'id' ]\n"
        ),
        "{trimmed}"
    );
    assert!(trimmed.contains("where an error starts in the full output (the file)."));
    assert!(!trimmed.contains('\u{1b}'));
    // `maxLines` holds for a digest too.
    assert!(trim_log(&failing_run(), 8, 7_500, READER).lines().count() <= 9);
}
