//! The wait after a write, on a session's state fed by hand, on paused time: quiet, a match,
//! the timeout, the exit; and the checks of its arguments.

#![allow(clippy::unwrap_used, clippy::expect_used)] // a failing unwrap is a failing test

use super::super::run::State;
use super::super::tests::new_session;
use super::*;
use crate::session::Limits;
use std::sync::Arc;

fn shared() -> Arc<Shared> {
    let new = new_session(vec!["sh".into()]);
    Arc::new(Shared::new(State::new(&new, Limits::default())))
}

fn wait(quiet_ms: u64, until: Option<&str>, timeout_s: u64) -> Wait {
    Wait::new(Some(quiet_ms), until, Some(timeout_s), 100).unwrap()
}

/// Writes each `(after_ms, bytes)` to the session's output, on paused time.
fn program(shared: &Arc<Shared>, script: Vec<(u64, &'static [u8])>) {
    let shared = Arc::clone(shared);
    tokio::spawn(async move {
        for (after, bytes) in script {
            tokio::time::sleep(Duration::from_millis(after)).await;
            shared.output(bytes);
        }
    });
}

async fn run(shared: &Arc<Shared>, from: u64, wait: &Wait) -> (Waited, Duration) {
    run_echo(shared, from, wait, None).await
}

async fn run_echo(
    shared: &Arc<Shared>,
    from: u64,
    wait: &Wait,
    echo: Option<&str>,
) -> (Waited, Duration) {
    let mark = Mark {
        from,
        pending: String::new(),
    };
    run_from(shared, mark, wait, echo).await
}

async fn run_from(
    shared: &Arc<Shared>,
    mark: Mark,
    wait: &Wait,
    echo: Option<&str>,
) -> (Waited, Duration) {
    let events = shared.events.subscribe();
    let started = Instant::now();
    let waited = wait_on(shared, events, &mark, wait, echo).await;
    (waited, started.elapsed())
}

#[tokio::test(start_paused = true)]
async fn the_prompt_on_screen_before_the_write_is_not_matched() {
    let shared = shared();
    shared.output(b"done\r\nuser@host:~$ ");
    // Taken as `write_and_wait` takes it, the prompt pending.
    let mark = Mark::now(&shared);
    assert_eq!(mark.pending, "user@host:~$");
    program(
        &shared,
        vec![(10, b"ls\r\n"), (500, b"a.txt\r\nuser@host:~$ ")],
    );
    let echo = typed_line(b"ls\r");
    let prompt = wait(10_000, Some(r"\$\s*$"), 10);
    let (waited, took) = run_from(&shared, mark, &prompt, echo.as_deref()).await;
    assert_eq!(
        (waited.reason, took),
        (WaitEnd::Matched, Duration::from_millis(510)),
        "on the prompt after the command, not the one before the write"
    );
}

#[tokio::test(start_paused = true)]
async fn the_prompt_before_the_write_is_not_matched_without_an_echo_either() {
    let shared = shared();
    shared.output(b"user@host:~$ ");
    let mark = Mark::now(&shared);
    let (waited, _) = run_from(&shared, mark, &wait(100, Some(r"\$\s*$"), 2), None).await;
    assert_eq!(waited.reason, WaitEnd::Timeout);
}

#[test]
fn an_echo_in_progress_is_found_on_a_long_line_in_linear_time() {
    let line = "x".repeat(4_000) + "npm ru";
    assert!(echo_in_progress(&line, "npm run build"));
    assert!(!echo_in_progress(&line, "cargo"));
    // Checked on every output burst: a full line of 4,096 characters, many times over. The
    // quadratic scan took seconds here; the bounded one takes microseconds.
    let full = "y".repeat(4_096);
    let started = std::time::Instant::now();
    for _ in 0..5_000 {
        assert!(!echo_in_progress(&full, "ab"));
    }
    assert!(
        started.elapsed() < Duration::from_secs(1),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test(start_paused = true)]
async fn a_wait_ends_once_the_output_has_been_quiet() {
    let shared = shared();
    program(&shared, vec![(100, b"one\r\n"), (200, b"two\r\n")]);
    let (waited, took) = run(&shared, 0, &wait(500, None, 10)).await;
    assert_eq!(waited.reason, WaitEnd::Quiet);
    assert_eq!(
        took,
        Duration::from_millis(800),
        "500 ms after the last output"
    );
    assert_eq!((waited.from, waited.cursor), (0, 8));
}

#[tokio::test(start_paused = true)]
async fn a_wait_with_no_output_at_all_is_quiet_after_quiet_ms() {
    let shared = shared();
    let (waited, took) = run(&shared, 0, &wait(50, None, 10)).await;
    assert_eq!(
        (waited.reason, took),
        (WaitEnd::Quiet, Duration::from_millis(50))
    );
}

#[tokio::test(start_paused = true)]
async fn a_wait_ends_when_the_pattern_matches_the_stripped_output_since_the_write() {
    let shared = shared();
    shared.output(b"ready on port 1\r\n");
    let from = shared.lock().log.end();
    program(
        &shared,
        vec![
            (100, b"compiling\r\n"),
            (100, b"\x1b[32mready\x1b[0m on port "),
            (100, b"3000\r\n"),
            (100, b"more\r\n"),
        ],
    );
    let (waited, took) = run(
        &shared,
        from,
        &wait(10_000, Some(r"ready on port \d{4}"), 10),
    )
    .await;
    assert_eq!(waited.reason, WaitEnd::Matched);
    assert_eq!(took, Duration::from_millis(300), "not on the earlier line");
    assert_eq!(waited.from, from);
}

#[tokio::test(start_paused = true)]
async fn a_pattern_matches_the_line_being_written_a_prompt() {
    let shared = shared();
    program(&shared, vec![(100, b"done\r\n$ ")]);
    let (waited, _) = run(&shared, 0, &wait(10_000, Some(r"\$\s*$"), 10)).await;
    assert_eq!(waited.reason, WaitEnd::Matched);
}

#[tokio::test(start_paused = true)]
async fn a_wait_on_chatty_output_ends_at_its_timeout() {
    let shared = shared();
    program(&shared, vec![(100, b"tick\r\n"); 50]);
    let (waited, took) = run(&shared, 0, &wait(500, Some("never"), 2)).await;
    assert_eq!(
        (waited.reason, took),
        (WaitEnd::Timeout, Duration::from_secs(2))
    );
}

#[tokio::test(start_paused = true)]
async fn a_wait_ends_when_the_program_exits_and_a_last_match_wins() {
    let shared = shared();
    let ending = Arc::clone(&shared);
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        ending.finish(Some(0));
    });
    let (waited, took) = run(&shared, 0, &wait(5_000, None, 10)).await;
    assert_eq!(
        (waited.reason, took),
        (WaitEnd::Exit, Duration::from_millis(100))
    );
    let (waited, _) = run(&shared, 0, &wait(5_000, None, 10)).await;
    assert_eq!(waited.reason, WaitEnd::Exit, "already ended: at once");

    let shared = self::shared();
    shared.output(b"bye\r\n");
    shared.finish(Some(0));
    let (waited, _) = run(&shared, 0, &wait(5_000, Some("bye"), 10)).await;
    assert_eq!(waited.reason, WaitEnd::Matched);
}

#[tokio::test(start_paused = true)]
async fn a_flood_is_checked_on_the_end_of_the_output_only() {
    let shared = shared();
    shared.output(b"first\r\n");
    // More than the haystack of finished lines, then the match.
    let line = "x".repeat(99) + "\n";
    for _ in 0..(HAYSTACK_CHARS / 100 + 10) {
        shared.output(line.as_bytes());
    }
    program(&shared, vec![(100, b"ready\r\n")]);
    let (waited, _) = run(&shared, 0, &wait(5_000, Some(r"(?m)^x+\nready$"), 10)).await;
    assert_eq!(waited.reason, WaitEnd::Matched);
    let (waited, _) = run(&shared, 0, &wait(50, Some("first"), 2)).await;
    assert_eq!(
        waited.reason,
        WaitEnd::Timeout,
        "the start of a long output is out of the haystack"
    );
}

#[test]
fn the_arguments_default_and_are_checked_against_their_ranges() {
    let defaults = Wait::new(None, None, None, 100).unwrap();
    assert_eq!(defaults.quiet, Duration::from_millis(500));
    assert_eq!(defaults.timeout, Duration::from_secs(10));
    assert!(defaults.until.is_none());
    assert_eq!(
        Wait::new(None, None, None, 1).unwrap().timeout,
        Duration::from_secs(5),
        "agentWaitMaxS is at least 5, and the default timeout fits under it"
    );
    assert_eq!(
        Wait::new(Some(49), None, None, 100).unwrap_err(),
        WaitError::Quiet
    );
    assert_eq!(
        Wait::new(Some(10_001), None, None, 100).unwrap_err(),
        WaitError::Quiet
    );
    assert_eq!(
        Wait::new(None, None, Some(101), 100).unwrap_err(),
        WaitError::Timeout { max: 100 }
    );
    assert_eq!(
        Wait::new(None, None, Some(0), 100).unwrap_err(),
        WaitError::Timeout { max: 100 }
    );
    assert_eq!(
        Wait::new(None, None, Some(110), 500).unwrap().timeout,
        Duration::from_secs(110),
        "agentWaitMaxS is at most 110"
    );
}

#[test]
fn a_pattern_is_bounded_and_has_no_look_around_or_back_references() {
    let long = "a".repeat(MAX_PATTERN_CHARS + 1);
    assert_eq!(
        Wait::new(None, Some(&long), None, 100).unwrap_err(),
        WaitError::PatternTooLong
    );
    for refused in [r"(?=x)", r"(a)\1", r"(unclosed"] {
        assert!(
            matches!(
                Wait::new(None, Some(refused), None, 100),
                Err(WaitError::Pattern(_))
            ),
            "{refused}"
        );
    }
    // Small to write, huge once compiled: refused by the size limit, not compiled for long.
    let started = std::time::Instant::now();
    assert!(matches!(
        Wait::new(None, Some(r"\w{1000}\w{1000}\w{1000}"), None, 100),
        Err(WaitError::Pattern(_))
    ));
    assert!(started.elapsed() < Duration::from_secs(2));
}

#[tokio::test(start_paused = true)]
async fn a_pattern_arriving_after_a_long_silence_still_matches() {
    let shared = shared();
    program(&shared, vec![(5_000, b"ready\r\n")]);
    let (waited, took) = run(&shared, 0, &wait(100, Some("ready"), 10)).await;
    assert_eq!(
        (waited.reason, took),
        (WaitEnd::Matched, Duration::from_secs(5)),
        "quietMs does not end a wait that has a pattern"
    );
    let (waited, took) = run(&shared, 0, &wait(100, Some("never"), 2)).await;
    assert_eq!(
        (waited.reason, took),
        (WaitEnd::Timeout, Duration::from_secs(2))
    );
}

#[tokio::test(start_paused = true)]
async fn the_echo_of_the_typed_text_is_not_matched() {
    let shared = shared();
    let echo = typed_line(b"npm run build\r");
    assert_eq!(echo.as_deref(), Some("npm run build"));
    // The shell redraws the prompt before the echo; the output comes later.
    program(
        &shared,
        vec![
            (10, b"\r\nuser@host:~$ npm run build\r\n"),
            (3_000, b"> bundling\r\nbuild done\r\n"),
        ],
    );
    let (waited, took) = run_echo(&shared, 0, &wait(100, Some("build"), 10), echo.as_deref()).await;
    assert_eq!(waited.reason, WaitEnd::Matched);
    assert_eq!(
        took,
        Duration::from_millis(3_010),
        "not at the echo, on the output's `build`"
    );
}

#[tokio::test(start_paused = true)]
async fn an_echo_still_arriving_is_not_matched_either() {
    let shared = shared();
    program(&shared, vec![(10, b"$ npm run bu"), (100, b"ild\r\n")]);
    let (waited, _) = run_echo(
        &shared,
        0,
        &wait(100, Some("build"), 2),
        typed_line(b"npm run build\r").as_deref(),
    )
    .await;
    assert_eq!(waited.reason, WaitEnd::Timeout);
}

#[tokio::test(start_paused = true)]
async fn without_an_echo_everything_after_the_write_is_matched() {
    let shared = shared();
    program(&shared, vec![(100, b"Password: \r\ntoken accepted\r\n")]);
    let (waited, took) = run_echo(
        &shared,
        0,
        &wait(100, Some("accepted"), 10),
        typed_line(b"hunter2\r").as_deref(),
    )
    .await;
    assert_eq!(
        (waited.reason, took),
        (WaitEnd::Matched, Duration::from_millis(100))
    );
}

#[test]
fn the_typed_line_has_no_control_keys_or_trailing_newline() {
    assert_eq!(typed_line(b"ls -l\r\n").as_deref(), Some("ls -l"));
    assert_eq!(typed_line(b"\x1b[A\r").as_deref(), None);
    assert_eq!(typed_line(b"\x03").as_deref(), None);
    assert_eq!(typed_line(b"echo a\recho b\r").as_deref(), Some("echo b"));
}
