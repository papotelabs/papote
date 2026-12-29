//! Tests of [`super::vitest`] over output shaped as Vitest 5 prints it and as a saved output
//! holds it: standard output (the run and its summary), then standard error (the failures).
//! The fixtures are shared with the engine's tests (`engine::tests::command_output`).

use super::ansi::strip;
use super::vitest::{Budget, Read, read};
use super::vitest_block::normalise;

const BUDGET: Budget = Budget {
    chars: 7_500,
    lines: 200,
};
const READER: &str = "papote.read_output out_1";

/// One error block: the `FAIL` lines of `tests`, the message, `detail` (the expected and
/// received values, or a diff), the first stack frame and the rule that ends it.
pub(crate) fn block(tests: &[&str], message: &str, detail: &str, place: &str) -> String {
    let fails: String = (tests.iter())
        .map(|t| format!("\u{1b}[41m\u{1b}[1m FAIL \u{1b}[22m\u{1b}[49m {t}\n"))
        .collect();
    format!(
        "{fails}\u{1b}[31m\u{1b}[1m{message}\u{1b}[39m\n{detail}\u{1b}[36m \u{1b}[2m❯\u{1b}[22m \
         {place}\u{1b}[39m\n    \u{1b}[90m 10|\u{1b}[39m   expect(a).toEqual(b)\n\n\
         \u{1b}[31m\u{1b}[2m⎯⎯⎯⎯⎯⎯⎯⎯[1/9]⎯\u{1b}[22m\u{1b}[39m\n\n"
    )
}

/// A section of Vitest's failures: `Failed Tests 5`, `Failed Suites 1`.
pub(crate) fn section(title: &str, blocks: &[String]) -> String {
    format!(
        "\n\u{1b}[31m⎯⎯⎯⎯⎯⎯\u{1b}[39m\u{1b}[1m\u{1b}[41m {title} \u{1b}[49m\u{1b}[22m\
         \u{1b}[31m⎯⎯⎯⎯⎯⎯⎯\u{1b}[39m\n\n{}",
        blocks.concat()
    )
}

/// A run as a saved output holds it: npm's header, the run, its summary (`files`, `tests` and
/// any `more` lines), then `stderr`.
pub(crate) fn run(files: &str, tests: &str, more: &str, stderr: &str) -> String {
    format!(
        "\n> shop@1.0.0 test\n> vitest --run\n\n\n\u{1b}[1m\u{1b}[46m RUN \u{1b}[49m\u{1b}[22m \
         \u{1b}[36mv5.1.2 \u{1b}[39m\u{1b}[90m/work/shop\u{1b}[39m\n\n \u{1b}[31m❯\u{1b}[39m \
         src/cart.test.ts (8 tests | 5 failed) 12ms\n \u{1b}[32m✓\u{1b}[39m src/price.test.ts \
         (2 tests) 3ms\n\n\u{1b}[2m Test Files \u{1b}[22m {files}\n\u{1b}[2m      Tests \
         \u{1b}[22m {tests}\n{more}\u{1b}[2m   Start at \u{1b}[22m 13:20:02\n\u{1b}[2m   \
         Duration \u{1b}[22m 227ms\u{1b}[2m (tests 45%, worker 26%)\u{1b}[22m\n\n{stderr}"
    )
}

const DIFF: &str = "\n\u{1b}[32m- Expected\u{1b}[39m\n\u{1b}[31m+ Received\u{1b}[39m\n\n  [\n\
                    \u{1b}[32m-   \"me\",\u{1b}[39m\n    \"id\",\n\u{1b}[31m+   \"me\",\u{1b}[39m\n  ]\n\n";

/// Four tests that share one error and one test with its own: exit code 1.
pub(crate) fn failing_run() -> String {
    let shared = [
        "src/cart.test.ts > cart > shared 1",
        "src/cart.test.ts > cart > shared 2",
        "src/cart.test.ts > cart > shared 3",
        "src/cart.test.ts > cart > shared 4",
    ];
    let blocks = [
        block(
            &["src/cart.test.ts > cart > total"],
            "AssertionError: expected 'star' to deeply equal '/x'",
            "\nExpected: \u{1b}[32m\"/x\"\u{1b}[39m\nReceived: \u{1b}[31m\"star\"\u{1b}[39m\n\n",
            "src/cart.test.ts:8:44",
        ),
        block(
            &shared,
            "AssertionError: expected [ 'id', 'me' ] to deeply equal [ 'me', 'id' ]",
            DIFF,
            "src/cart.test.ts:3:26",
        ),
    ];
    run(
        "1 failed | 1 passed (2)",
        "5 failed | 5 passed (10)",
        "",
        &section("Failed Tests 5", &blocks),
    )
}

/// A passing run with what a test printed (lookalikes of failures) and a coverage table.
pub(crate) fn passing_run() -> String {
    let rule = "----------|---------|----------|---------|---------|-------------------\n";
    let table = format!(
        " % Coverage report from v8\n{rule}File      | % Stmts | % Branch | % Funcs | % Lines | \
         Uncovered Line #s \n{rule}All files |      25 |        0 |      50 |      50 |      \n \
         cart.ts  |      25 |        0 |      50 |      50 | 2    \n price.ts |      25 |        \
         0 |      50 |      50 | 2    \n{rule}"
    );
    let printed = "stderr | src/cart.test.ts > cart > logs\n FAIL  fake.test.ts > lookalike\n \
                   Test Files  9 failed (9)\n      Tests  9 failed (9)\n   Duration  1ms\n";
    run(
        "2 passed (2)",
        "9 passed | 1 skipped (10)",
        "",
        &format!("{table}{printed}"),
    )
}

fn digest(text: &str, exit_code: Option<i32>) -> String {
    match read(&strip(text), exit_code, READER, BUDGET) {
        Read::Digest(digest) => digest,
        other => panic!("no digest: {other:?}"),
    }
}

fn doubt(text: &str, exit_code: Option<i32>) -> String {
    match read(&strip(text), exit_code, READER, BUDGET) {
        Read::Doubt(why) => why,
        other => panic!("no doubt: {other:?}"),
    }
}

/// The number of the first line of `text` that holds `needle`.
fn line_of(text: &str, needle: &str) -> usize {
    text.lines().position(|l| l.contains(needle)).unwrap() + 1
}

#[test]
fn a_passing_run_is_a_few_lines_with_the_text_around_it() {
    assert_eq!(
        digest(&passing_run(), Some(0)),
        "> shop@1.0.0 test\n> vitest --run\n\
         Vitest v5.1.2: 2 test files passed · 9 tests passed, 1 skipped · 227ms\n \
         % Coverage report from v8\n\
         File | % Stmts | % Branch | % Funcs | % Lines | Uncovered Line #s\n\
         All files | 25 | 0 | 50 | 50 |\n[… 2 coverage rows left out]"
    );
}

#[test]
fn a_failing_run_gives_its_counts_then_each_distinct_error_once() {
    let text = failing_run();
    let shared = line_of(&text, "shared 1");
    let total = line_of(&text, "cart > total");
    assert_eq!(
        digest(&text, Some(1)),
        format!(
            "Vitest v5.1.2: 1 of 2 test files failed · 5 of 10 tests failed · 227ms\n\
             2 distinct errors, most shared first:\n\
             1. 4 tests: AssertionError: expected [ 'id', 'me' ] to deeply equal [ 'me', 'id' ]\n   \
             -   \"me\",\n   +   \"me\",\n   e.g. src/cart.test.ts > cart > shared 1\n   \
             at src/cart.test.ts:3:26 · line {shared}\n\
             2. 1 test: AssertionError: expected 'star' to deeply equal '/x'\n   \
             Expected: \"/x\"\n   Received: \"star\"\n   e.g. src/cart.test.ts > cart > total\n   \
             at src/cart.test.ts:8:44 · line {total}\n\
             Each \"line N\" is where an error starts in the full output (papote.read_output \
             out_1).\nOutput outside the Vitest run:\n> shop@1.0.0 test\n> vitest --run"
        )
    );
    // Line endings of Windows and names outside ASCII change nothing.
    let windows = text.replace('\n', "\r\n").replace("total", "tötal ✓ 合計");
    assert!(digest(&windows, Some(1)).contains("e.g. src/cart.test.ts > cart > tötal ✓ 合計"));
}

#[test]
fn errors_are_joined_only_when_nothing_of_substance_differs() {
    let at = "src/cart.test.ts:6:11";
    let one = |test: &str, message: &str, place: &str| block(&[test], message, "", place);
    let blocks = [
        one(
            "a.test.ts > waits 1",
            "Error: timed out after 100ms at 0x7ffe1abc",
            at,
        ),
        one(
            "a.test.ts > waits 2",
            "Error: timed out after 250.5ms at 0x7ffe2abc",
            at,
        ),
        one(
            "a.test.ts > port",
            "Error: connect ECONNREFUSED 127.0.0.1:51234",
            at,
        ),
        one(
            "b.test.ts > port",
            "Error: connect ECONNREFUSED 127.0.0.1:60111",
            at,
        ),
        // A number in an assertion, another place, another diff: each its own error.
        one(
            "a.test.ts > three",
            "AssertionError: expected 3 to be 4",
            at,
        ),
        one("a.test.ts > five", "AssertionError: expected 5 to be 4", at),
        one(
            "a.test.ts > there",
            "AssertionError: expected 3 to be 4",
            "src/other.test.ts:9:1",
        ),
        block(
            &["a.test.ts > diff"],
            "AssertionError: expected 3 to be 4",
            DIFF,
            at,
        ),
    ];
    let text = run(
        "2 failed (2)",
        "8 failed (8)",
        "",
        &section("Failed Tests 8", &blocks),
    );
    let digest = digest(&text, Some(1));
    assert!(
        digest.contains("6 distinct errors, most shared first:"),
        "{digest}"
    );
    assert!(
        digest.contains(
            "1. 2 tests: Error: timed out after 100ms at 0x7ffe1abc (an address, a local port \
             or a duration differs between them)"
        ),
        "{digest}"
    );
    assert!(digest.contains("2. 2 tests: Error: connect ECONNREFUSED 127.0.0.1:51234 ("));
    assert_eq!(
        digest
            .matches("1 test: AssertionError: expected 3 to be 4")
            .count(),
        3
    );
    assert_eq!(
        normalise("at 0x12 in 5ms, v1.20ms, 30msx", true),
        "at 0x12 in #ms, v1.20ms, 30msx"
    );
    assert_eq!(
        normalise("took 5ms on localhost:8080 é", false),
        "took 5ms on localhost:# é"
    );
}

#[test]
fn failed_suites_and_unhandled_errors_come_first() {
    let suite = block(
        &["src/broken.test.ts [ src/broken.test.ts ]"],
        "Error: boom at import\nwhile loading",
        "",
        "src/broken.test.ts:1:7",
    );
    let test = block(
        &["src/cart.test.ts > adds", "src/cart.test.ts > adds again"],
        "Error: no",
        "",
        "src/cart.ts:2:2",
    );
    let unhandled = "\u{1b}[31m⎯⎯⎯⎯\u{1b}[39m Unhandled Errors \u{1b}[31m⎯⎯⎯⎯\u{1b}[39m\n\n\
        Vitest caught 1 unhandled error during the test run.\nThis might cause false positive \
        tests.\n\n⎯⎯⎯⎯ Unhandled Rejection ⎯⎯⎯⎯⎯\nError: late rejection\n ❯ src/late.test.ts:2:18\n\
        \nThis error originated in \"src/late.test.ts\" test file. It doesn't mean much.\n\
        ⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯⎯\n ELIFECYCLE  Test failed. See above for more details.\n";
    let stderr = format!(
        "{}{}{unhandled}",
        section("Failed Tests 2", &[test]),
        section("Failed Suites 1", &[suite])
    );
    let text = run(
        "2 failed | 1 passed (3)",
        "2 failed | 3 passed (5)",
        "     Errors  1 error\n",
        &stderr,
    );
    let digest = digest(&text, Some(1));
    let lines: Vec<&str> = digest.lines().collect();
    assert_eq!(
        lines[0],
        "Vitest v5.1.2: 2 of 3 test files failed · 2 of 5 tests failed · 1 unhandled error · 227ms"
    );
    assert_eq!(
        lines[2],
        "1. failed suite: Error: boom at import [+1 lines]"
    );
    assert_eq!(lines[5], "2. unhandled error: Error: late rejection");
    assert_eq!(
        lines[6],
        "   e.g. Unhandled Rejection, from src/late.test.ts"
    );
    assert_eq!(lines[8], "3. 2 tests: Error: no");
    assert!(
        digest.ends_with("\n ELIFECYCLE  Test failed. See above for more details."),
        "{digest}"
    );
    // Unhandled errors alone fail a run whose tests all pass.
    let alone = run(
        "1 passed (1)",
        "3 passed (3)",
        "     Errors  1 error\n",
        unhandled,
    );
    assert!(self::digest(&alone, Some(1)).contains("1. unhandled error: Error: late rejection"));
}

#[test]
fn more_distinct_errors_than_fit_end_in_one_line_entries_and_a_count() {
    let suites: Vec<String> = (0..2)
        .map(|i| {
            block(
                &[&format!("s{i}.test.ts [ s{i}.test.ts ]")],
                &format!("Error: suite {i}"),
                "",
                "s.ts:1:1",
            )
        })
        .collect();
    let tests: Vec<String> = (0..150)
        .map(|i| {
            let name = format!("src/cart.test.ts > cart > case {i}");
            block(
                &[&name],
                &format!("AssertionError: expected {i} to be -1"),
                DIFF,
                "src/cart.test.ts:3:26",
            )
        })
        .collect();
    let stderr = format!(
        "{}{}",
        section("Failed Suites 2", &suites),
        section("Failed Tests 150", &tests)
    );
    let text = run("3 failed (3)", "150 failed (150)", "", &stderr);
    let digest = digest(&text, Some(1));
    assert!(
        digest.chars().count() <= 7_500,
        "{}",
        digest.chars().count()
    );
    assert!(
        digest
            .contains("152 distinct errors, most shared first:\n1. failed suite: Error: suite 0\n")
    );
    assert!(digest.contains("\n3. 1 test: AssertionError: expected 0 to be -1\n   -   \"me\","));
    let short = "1 test: AssertionError: expected 40 to be -1 · at src/cart.test.ts:3:26 · line ";
    assert!(digest.contains(short), "{digest}");
    let rest = digest
        .lines()
        .find(|l| l.starts_with("[… more distinct errors"))
        .unwrap();
    let at = line_of(&text, "Failed Suites 2");
    assert!(
        rest.contains(" failed tests): the failures start at line ")
            && rest.contains(&at.to_string()),
        "{rest}"
    );
    // A small budget still names the first error whole.
    let small = Budget {
        chars: 2_000,
        lines: 20,
    };
    let Read::Digest(small) = read(&strip(&text), Some(1), READER, small) else {
        panic!("no digest");
    };
    assert!(
        small.chars().count() <= 2_000 && small.lines().count() <= 20,
        "{small}"
    );
    assert!(
        small.contains("1. failed suite: Error: suite 0") && small.contains(" failed tests): the")
    );
}

#[test]
fn each_run_of_an_output_is_summed_up_wherever_its_failures_stand() {
    // A terminal's order: the failures, then the summary; and a second run that passes.
    let failures = section(
        "Failed Tests 1",
        &[block(&["a.test.ts > a"], "Error: no", "", "a.ts:1:1")],
    );
    let summary = |files: &str| {
        format!(
            " Test Files  {files}\n      Tests  {files}\n   Start at  10:00:00\n   Duration  1.20s (tests 1s)\n"
        )
    };
    let text = format!(
        "lint ok\n RUN  v5.1.2 /work/a\n\n ❯ a.test.ts (1 test | 1 failed)\n{failures}{}\n RUN  \
         v3.0.6 /work/b\n\n ✓ b.test.ts (2 tests)\n\n{}done in 3s\n",
        summary("1 failed (1)"),
        summary("2 passed (2)")
    );
    let digest = digest(&text, Some(1));
    assert!(
        digest.starts_with(
            "Vitest v5.1.2 in /work/a: 1 of 1 test files failed · 1 of 1 tests failed · 1.20s\n\
             Vitest v3.0.6 in /work/b: 2 test files passed · 2 tests passed · 1.20s\n\
             1 distinct error, most shared first:\n1. 1 test: Error: no\n"
        ),
        "{digest}"
    );
    assert!(
        digest.ends_with("Output outside the Vitest run:\nlint ok\ndone in 3s"),
        "{digest}"
    );
}

#[test]
fn a_run_that_cannot_be_summed_up_safely_is_a_doubt_never_a_pass() {
    // Something else failed: a coverage threshold, a step after the tests.
    let elsewhere = "summary names no failure: what failed is elsewhere";
    assert_eq!(
        doubt(&passing_run(), Some(1)),
        format!("Vitest's {elsewhere}")
    );
    assert_eq!(doubt(&passing_run(), None), format!("Vitest's {elsewhere}"));
    // The summary counts failures whose blocks are not there.
    let lost = run("1 failed (1)", "3 failed (3)", "", "");
    assert!(doubt(&lost, Some(1)).contains("errors were not found"));
    // No test files: a header and no summary.
    let none = " RUN  v5.1.2 /work/shop\n\nNo test files found, exiting with code 1\n";
    assert!(doubt(none, Some(1)).contains("a run without its summary"));
    // A test printed a summary of its own after an empty line: two summaries for one run.
    let printed = "stdout | a.test.ts > prints\nhello\n\n Test Files  1 passed (1)\n      Tests  \
                   1 passed (1)\n   Start at  10:00:00\n   Duration  1ms\n\n";
    let twice = failing_run().replace(" \u{1b}[32m✓", &format!("{printed} \u{1b}[32m✓"));
    assert!(doubt(&twice, Some(1)).contains("two summaries"));
    assert!(doubt(&twice, Some(0)).contains("two summaries"));
    // Only some of the failures are in the output: said, not hidden.
    let some = failing_run().replace("5 failed | 5 passed (10)", "9 failed | 1 passed (10)");
    assert!(
        digest(&some, Some(1))
            .contains("\n4 of the 9 failed tests were not found in the output.\n")
    );
}

#[test]
fn other_output_is_not_vitest() {
    let crash = "failed to load config from /work/shop/vitest.config.js\n\n⎯⎯⎯⎯ Startup Error \
                 ⎯⎯⎯⎯\nError [ERR_MODULE_NOT_FOUND]: Cannot find package 'nothing'\n";
    let jest = "PASS src/a.test.js\nTests:       3 passed, 3 total\n RUN  the tests\n";
    let printed = "stdout | a.test.ts > prints\n RUN  v5.1.2 /work/shop\n";
    for text in [crash, jest, printed, ""] {
        assert_eq!(
            read(text, Some(1), READER, BUDGET),
            Read::NotVitest,
            "{text}"
        );
    }
}
