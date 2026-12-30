//! The built-in checks and a repository that changes under them. Checks that ended before a commit
//! (or a checkout) are out of date: what they found stays, as of their read, but no zero is claimed
//! from them. A commit or a `git add` between two ticks of checks under way starts them over, a few
//! times at most. A scan that reads the repository clears an earlier failure.

use serde_json::{Value, json};

use super::inspection::{count, findings, has_env, ran, slow_plugin, with_env};
use super::{Lab, call, commit_all, handler, kinds, plugin, repo, sh, tick, write};

/// Ticks until the checks and the history are read: a few at most on a small repository.
fn read_all(p: &mut papote_plugin_sdk::Server<crate::plugin::SecurityPlugin>) -> Value {
    for _ in 0..3 {
        tick(p);
    }
    findings(p, json!({}))
}

fn holds(answer: &Value, path: &str) -> bool {
    kinds(answer).iter().any(|(_, at, _)| at == path)
}

#[test]
fn checks_done_before_a_commit_are_out_of_date_everywhere_and_keep_what_they_read() {
    let lab = repo();
    let mut p = plugin(&lab);
    findings(&mut p, json!({}));
    let done = read_all(&mut p);
    assert_eq!(done["checks"]["state"], "done", "{done}");

    write(&lab, ".env", "API_URL=https://example.test\n");
    commit_all(&lab);
    let after = findings(&mut p, json!({}));
    assert_eq!(after["checks"]["state"], "outOfDate", "a commit since, yet said done: {after}");
    assert_eq!(after["checks"]["finishedAt"], done["checks"]["finishedAt"]);
    // What they found stays shown as of their read: the commit since is not in it.
    assert!(!has_env(&after), "{after}");
    assert_eq!(handler(&mut p, "scans", json!({})).unwrap()["checks"]["state"], "outOfDate");
    assert_eq!(handler(&mut p, "summary", json!({})).unwrap()["checks"]["state"], "outOfDate");

    // Not read again on their own: Scan again reads the repository as it is now.
    tick(&mut p);
    assert_eq!(findings(&mut p, json!({}))["checks"]["state"], "outOfDate");
    findings(&mut p, json!({ "refresh": true }));
    let read = read_all(&mut p);
    assert_eq!(read["checks"]["state"], "done", "{read}");
    assert!(has_env(&read), "{read}");
}

#[test]
fn checks_of_a_repository_with_no_commit_are_done_until_the_first_one() {
    let lab = Lab::new();
    sh(&lab, &["init", "-q"]);
    let mut p = plugin(&lab);
    findings(&mut p, json!({}));
    assert_eq!(read_all(&mut p)["checks"]["state"], "done");

    write(&lab, "README.md", "hello\n");
    commit_all(&lab);
    assert_eq!(findings(&mut p, json!({}))["checks"]["state"], "outOfDate");
}

#[test]
fn a_file_staged_between_two_ticks_starts_the_checks_over_and_is_found() {
    let lab = repo();
    let (mut p, slow) = slow_plugin(&lab, 1);
    findings(&mut p, json!({}));
    tick(&mut p);
    let listed = count(&slow, |args| ran(args, "ls-files"));

    write(&lab, ".env", "API_URL=https://example.test\n");
    sh(&lab, &["add", ".env"]);
    tick(&mut p);
    let read = findings(&mut p, json!({}));
    assert!(holds(&read, ".env"), "a file staged between two ticks was missed: {read}");
    assert_eq!(count(&slow, |args| ran(args, "ls-files")), listed * 2, "the listings were not read again");
}

#[test]
fn a_commit_between_two_ticks_starts_the_checks_over_at_the_new_head() {
    let lab = repo();
    let (mut p, _) = slow_plugin(&lab, 1);
    findings(&mut p, json!({}));
    tick(&mut p);

    write(&lab, ".env", "API_URL=https://example.test\n");
    commit_all(&lab);
    let read = read_all(&mut p);
    assert!(has_env(&read), "{read}");
    assert_eq!(read["checks"]["state"], "done", "{read}");
}

#[test]
fn head_moved_alone_between_two_ticks_starts_the_checks_over() {
    let lab = with_env();
    let (mut p, slow) = slow_plugin(&lab, 1);
    findings(&mut p, json!({}));
    tick(&mut p);
    let listed = count(&slow, |args| ran(args, "ls-files"));

    // HEAD moves, the index stays as it was.
    sh(&lab, &["reset", "-q", "--soft", "HEAD~1"]);
    let read = read_all(&mut p);
    assert_eq!(count(&slow, |args| ran(args, "ls-files")), listed * 2, "HEAD moved, yet the checks went on");
    assert_eq!(read["checks"]["state"], "done", "{read}");
}

#[test]
fn a_repository_that_keeps_changing_fails_the_checks_plainly_after_a_few_restarts() {
    let lab = repo();
    let (mut p, slow) = slow_plugin(&lab, 0);
    findings(&mut p, json!({}));
    for n in 0..8 {
        slow.borrow_mut().left = 1;
        tick(&mut p);
        write(&lab, &format!("notes/{n}.txt"), "more\n");
        sh(&lab, &["add", "notes"]);
    }
    let failed = findings(&mut p, json!({}));
    assert_eq!(failed["checks"]["state"], "failed", "{failed}");
    let message = failed["checks"]["message"].as_str().unwrap();
    assert!(message.contains("changed") && message.contains("not checked"), "{message}");

    let listed = count(&slow, |args| ran(args, "ls-files"));
    tick(&mut p);
    assert_eq!(count(&slow, |args| ran(args, "ls-files")), listed, "started over with no end");
}

#[test]
fn the_first_note_of_scan_names_the_leak_checks_when_they_are_out_of_date() {
    let off = json!({ "id": "semgrep", "label": "Semgrep", "on": false, "state": "notRun" });
    let note = crate::jobs::unread_note(std::slice::from_ref(&off), &json!({ "state": "outOfDate", "commit": "abcdef0" })).unwrap();
    assert!(note.contains("the built-in leak checks (out of date)") && note.contains("all clear"), "{note}");
    assert!(!note.contains("Semgrep"), "{note}");
    let history = crate::jobs::unread_note(&[], &json!({ "state": "running", "reading": "history" })).unwrap();
    assert!(history.contains("(reading the history)"), "{history}");
    assert!(crate::jobs::unread_note(&[off], &json!({ "state": "done" })).is_none());
}

#[test]
fn a_scan_after_the_checks_failed_says_they_are_done() {
    let lab = with_env();
    let (mut p, _) = slow_plugin(&lab, 2);
    findings(&mut p, json!({}));
    tick(&mut p);
    tick(&mut p);
    assert_eq!(findings(&mut p, json!({}))["checks"]["state"], "failed");

    let scanned = call(&mut p, "scan", json!({})).unwrap();
    assert_eq!(scanned["checks"]["state"], "done", "{}", scanned["checks"]);
    assert!(has_env(&scanned));
    assert_eq!(findings(&mut p, json!({}))["checks"]["state"], "done");
}
