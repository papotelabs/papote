//! Tests of which errors a Vitest digest lists once they do not all fit
//! ([`super::vitest_render`]): every test file with a failure before a file's second line, and
//! the errors alike but for their diff on one line, nothing left uncounted.

use super::ansi::strip;
use super::vitest::{Budget, Read, read};
use super::vitest_tests::{block, run, section};

const BUDGET: Budget = Budget {
    chars: 7_500,
    lines: 200,
};
/// Room for the first error alone.
const SMALL: Budget = Budget {
    chars: 500,
    lines: 20,
};

/// 40 errors of two tests each in one test file, alike but for their diff, then `more` blocks
/// of one test each.
fn text(more: &[String]) -> String {
    let mut blocks: Vec<String> = (0..40)
        .map(|i| {
            let get = format!("main  src/trie.test.ts > case {i} > GET");
            let all = format!("main  src/trie.test.ts > case {i} > ALL");
            block(
                &[&get, &all],
                "AssertionError: expected [ …(2) ] to deeply equal [ …(2) ]",
                &format!("\n- Expected\n+ Received\n\n-   \"h{i}\",\n+   \"m{i}\",\n\n"),
                "src/common.case.ts:5:5",
            )
        })
        .collect();
    blocks.extend_from_slice(more);
    let failed = 80 + more.len();
    let tests = format!("{failed} failed ({failed})");
    run(
        "3 failed (3)",
        &tests,
        "",
        &section("Failed Tests", &blocks),
    )
}

fn digest(text: &str, budget: Budget) -> String {
    match read(&strip(text), Some(1), "papote.read_output out_1", budget) {
        Read::Digest(digest) => digest,
        other => panic!("no digest: {other:?}"),
    }
}

#[test]
fn a_failure_alone_in_its_test_file_is_listed_before_a_file_gets_a_second_line() {
    let text = text(&[
        block(
            &["main  src/utils/cookie.test.ts > Set cookie > maxAge is 0"],
            "AssertionError: expected 'a' to be 'a; Max-Age=0'",
            "",
            "src/utils/cookie.test.ts:4:2",
        ),
        block(
            &["|main| src/url.test.ts > mergePath"],
            "AssertionError: expected '/book/' to be '/book'",
            "",
            "src/common.case.ts:9:1",
        ),
    ]);
    let listed = digest(&text, BUDGET);
    let at = |needle: &str| {
        listed
            .find(needle)
            .unwrap_or_else(|| panic!("{needle}: {listed}"))
    };
    let cookie = at(
        ". 1 test: AssertionError: expected 'a' to be 'a; Max-Age=0' · at \
                     src/utils/cookie.test.ts:4:2 · line ",
    );
    // The test file is named when the error was thrown in another file.
    let url = at("to be '/book' · in src/url.test.ts · at src/common.case.ts:9:1 · line ");
    assert!(cookie < url && url < at(" diffs: "), "{listed}");
    assert!(
        listed.chars().count() <= 7_500 && !listed.contains("not listed"),
        "{listed}"
    );
    // Without room for them, the closing line says how many test files have no error listed.
    let small = digest(&text, SMALL);
    assert!(
        small.contains("(41 in 80 failed tests, 2 test files with no error listed): the"),
        "{small}"
    );
}

#[test]
fn one_line_entries_alike_but_for_their_diff_are_folded_and_every_test_is_counted() {
    let others: Vec<String> = (0..3)
        .map(|i| {
            let test = format!("main  src/trie.test.ts > other {i}");
            let message = format!("Error: other {i}");
            block(&[&test], &message, "", "src/trie.test.ts:7:7")
        })
        .collect();
    let text = text(&others);
    let listed = digest(&text, BUDGET);
    assert!(
        listed.contains("43 distinct errors, most shared first:") && !listed.contains("not listed"),
        "{listed}"
    );
    // Whole entries of 2 tests, then the others on one line: `15. 52 tests, 26 diffs: …`.
    let whole = listed.matches(". 2 tests: ").count();
    let folded = listed.lines().find(|l| l.contains(" diffs: ")).unwrap();
    let n: Vec<usize> = (folded.split([' ', '.', ',']))
        .filter_map(|word| word.parse().ok())
        .collect();
    assert_eq!((whole + n[2], 2 * whole + n[1]), (40, 80), "{listed}");
    assert!(
        folded.contains("equal [ …(2) ] · in src/trie.test.ts · at src/common.case.ts:5:5 · line "),
        "{folded}"
    );
    assert_eq!(listed.matches(" 1 test: Error: other ").count(), 3);
    // Not shown, its errors and tests are counted, and its test file is not said to be missing.
    let small = digest(&text, SMALL);
    assert!(small.contains("(42 in 81 failed tests): the"), "{small}");
}
