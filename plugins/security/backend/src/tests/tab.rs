//! The tab's handlers against the runner's 15 s: none reads the repository's files or history or
//! probes a program; the jobs timer does, a slice a tick.

use serde_json::{Value, json};

use super::{Ran, Runs, commit_all, github_token, handler, plugin_runs, repo, scan_state, tick, write};
use crate::jobs::PROBE_MS;

/// The git commands that read the repository's content: the checks' and the history's.
fn read_content(ran: &Ran) -> bool {
    ["grep", "log", "ls-files", "for-each-ref", "rev-list"].iter().any(|command| ran.git_ran(command))
}

/// Ticks until the tab says the checks are done; the answer of `scans`.
fn tick_until_checked(p: &mut papote_plugin_sdk::Server<crate::plugin::SecurityPlugin>) -> Value {
    for _ in 0..20 {
        tick(p);
        let scans = handler(p, "scans", json!({})).unwrap();
        if scans["checks"]["state"] == "done" {
            return scans;
        }
    }
    panic!("the checks never finished");
}

fn clear(runs: &Runs) {
    *runs.borrow_mut() = Ran::default();
}

#[test]
fn opening_the_tab_reads_nothing_in_the_handler_and_the_timer_reads_the_checks_and_the_history() {
    let lab = repo();
    let token = github_token();
    write(&lab, "old.txt", &format!("{token}\n"));
    commit_all(&lab);
    std::fs::remove_file(lab.ws().join("old.txt")).unwrap();
    commit_all(&lab);
    let (mut p, _, runs) = plugin_runs(&lab, json!({}), &[]);

    let first = handler(&mut p, "findings", json!({})).unwrap();

    assert!(!read_content(&runs.borrow()), "the handler read the repository: {:?}", runs.borrow().gits);
    assert_eq!(first["checks"]["state"], "running");
    assert_eq!(first["findings"], json!([]));

    tick_until_checked(&mut p);
    let read = handler(&mut p, "findings", json!({})).unwrap();
    let kinds: Vec<&str> = read["findings"].as_array().unwrap().iter().map(|f| f["kind"].as_str().unwrap()).collect();
    assert_eq!(kinds, vec!["history"], "{read}");
    assert!(!read.to_string().contains(&token), "a value reached the tab");
}

#[test]
fn polling_and_reading_again_run_no_check_until_scan_again() {
    let lab = repo();
    let (mut p, _, runs) = plugin_runs(&lab, json!({}), &[]);
    handler(&mut p, "findings", json!({})).unwrap();
    tick_until_checked(&mut p);
    clear(&runs);

    let scans = handler(&mut p, "scans", json!({})).unwrap();
    handler(&mut p, "findings", json!({})).unwrap();

    assert!(!read_content(&runs.borrow()), "{:?}", runs.borrow().gits);
    assert_eq!(scans["scans"].as_array().unwrap().len(), 7);
    assert!(scans.get("findings").is_none(), "the poll carries the findings");

    let again = handler(&mut p, "findings", json!({ "refresh": true })).unwrap();
    assert_eq!(again["checks"]["state"], "running");
    assert!(!read_content(&runs.borrow()));
    tick(&mut p);
    assert!(runs.borrow().git_ran("grep"), "the timer did not run the checks again: {:?}", runs.borrow().gits);
}

#[test]
fn a_scanner_the_tab_starts_is_probed_by_the_timer_once_and_briefly() {
    let lab = repo();
    let (mut p, spawned, runs) = plugin_runs(&lab, json!({ "gitleaks": true }), &[("gitleaks", None)]);

    let asked = handler(&mut p, "findings", json!({ "start": ["gitleaks"] })).unwrap();

    assert!(runs.borrow().probes.is_empty(), "the handler probed a program");
    assert_eq!(scan_state(&asked, "gitleaks")["state"], "queued");
    tick(&mut p);
    assert_eq!(runs.borrow().probes.len(), 1);
    assert!(runs.borrow().probes[0].timeout_ms <= PROBE_MS && PROBE_MS <= 5_000);
    assert_eq!(spawned.borrow().len(), 1);

    handler(&mut p, "stop", json!({})).unwrap();
    handler(&mut p, "runAll", json!({})).unwrap();
    tick(&mut p);
    assert_eq!(runs.borrow().probes.len(), 1, "a program that answered was probed again");
    assert_eq!(spawned.borrow().len(), 2);
}

#[test]
fn checks_cut_short_by_a_restart_are_said_interrupted_and_not_run_again_on_their_own() {
    let lab = repo();
    let (mut p, _, _) = plugin_runs(&lab, json!({}), &[]);
    handler(&mut p, "findings", json!({})).unwrap();
    // A tick that never ended: its marker stays.
    let store = lab.ws().join(".git").join("papote-security");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join(crate::checks::MARKER), "{}").unwrap();

    let (mut restarted, _, runs) = plugin_runs(&lab, json!({}), &[]);
    let answer = handler(&mut restarted, "findings", json!({})).unwrap();
    tick(&mut restarted);

    assert_eq!(answer["checks"]["state"], "interrupted");
    assert!(!runs.borrow().git_ran("grep"), "the checks ran again on their own");
    assert_eq!(handler(&mut restarted, "findings", json!({ "refresh": true })).unwrap()["checks"]["state"], "running");
}

#[test]
fn run_all_from_the_tab_with_no_scanner_on_says_so() {
    let lab = repo();
    let (mut p, _, _) = plugin_runs(&lab, json!({}), &[]);

    let answer = handler(&mut p, "runAll", json!({})).unwrap();

    assert_eq!(answer["notes"][0], crate::tools::NONE_ON);
}
