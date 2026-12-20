//! What Security tells the status bar's tray (`activity.rs`, `jobs/shown.rs`): each running
//! scanner with its step, the scanners image being built, and the history being read, each ended
//! however its work ends.

use papote_plugin_sdk::background::take_sent;
use serde_json::{Value, json};

use super::docker::FakeDocker;
use super::{call, commit_all, github_token, leak_sarif, plugin_docker, plugin_with, plugin_with_budget, printed, repo, tick, write};

/// The `background.*` notifications sent on this thread since the last read, as
/// `(method, params)`.
fn sent() -> Vec<(String, Value)> {
    let read = |line: &String| {
        let message: Value = serde_json::from_str(line).unwrap();
        (message["method"].as_str().unwrap().to_owned(), message["params"].clone())
    };
    take_sent().iter().map(read).collect()
}

/// The methods of the notifications about the activity `id`, in order.
fn about<'a>(sent: &'a [(String, Value)], id: &str) -> Vec<&'a str> {
    sent.iter().filter(|(_, params)| params["id"] == id).map(|(method, _)| method.as_str()).collect()
}

/// The values the updates of the activity `id` gave `field`, in order.
fn told<'a>(sent: &'a [(String, Value)], id: &str, field: &str) -> Vec<&'a Value> {
    sent.iter().filter(|(_, params)| params["id"] == id).filter_map(|(_, params)| params.get(field)).collect()
}

fn start(scanner: &str) -> Value {
    json!({ "start": [scanner], "history": false })
}

#[test]
fn a_scanner_is_shown_with_its_step_until_it_ends_and_its_next_run_has_an_estimate() {
    let lab = repo();
    let token = github_token();
    write(&lab, "a.txt", &format!("{token}\n"));
    commit_all(&lab);
    let (mut p, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", printed(&leak_sarif(&token, "a.txt")))]);
    take_sent();

    call(&mut p, "scan", start("gitleaks")).unwrap();
    let started = sent();
    tick(&mut p);
    tick(&mut p);
    let ran = sent();

    assert_eq!(started[0].0, "background.begin", "{started:?}");
    assert_eq!(started[0].1["label"], "Scanning with Gitleaks");
    assert!(started[0].1.get("estimate").is_none(), "no run before it: {started:?}");
    assert_eq!(told(&started, "gitleaks", "detail"), [&json!("The history (1 of 2)")]);
    assert_eq!(told(&ran, "gitleaks", "detail"), [&json!("The files (2 of 2)")]);
    assert_eq!(told(&ran, "gitleaks", "progress"), [&json!(0.5)]);
    assert_eq!(ran.last().unwrap().0, "background.end", "{ran:?}");

    call(&mut p, "scan", start("gitleaks")).unwrap();
    let again = sent();
    assert!(again[0].1["estimate"]["remainingMs"].is_u64(), "the last run's duration: {again:?}");
}

#[test]
fn a_scanner_stopped_is_no_longer_shown() {
    let lab = repo();
    let (mut p, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", None)]);
    take_sent();
    call(&mut p, "scan", start("gitleaks")).unwrap();
    tick(&mut p);
    assert_eq!(about(&sent(), "gitleaks").last(), Some(&"background.update"), "still running");

    call(&mut p, "stop", json!({})).unwrap();

    assert_eq!(about(&sent(), "gitleaks"), ["background.end"]);
}

#[test]
fn the_scanners_image_is_shown_while_it_is_built_and_the_job_says_it_waits_on_it() {
    let lab = repo();
    let docker = FakeDocker::unbuilt(2).prints("gitleaks", printed("{}"));
    let (mut p, _, _) = plugin_docker(&lab, json!({ "gitleaks": true }), &[], docker);
    take_sent();

    call(&mut p, "scan", start("gitleaks")).unwrap();
    let started = sent();
    for _ in 0..12 {
        tick(&mut p);
    }
    let after = sent();

    assert_eq!(about(&started, "image"), ["background.begin"], "{started:?}");
    let begin = started.iter().find(|(_, params)| params["id"] == "image").unwrap();
    assert_eq!(begin.1["label"], "Building the scanners image");
    assert_eq!(told(&started, "gitleaks", "detail"), [&json!("Building the scanners image (the first time takes several minutes)")]);
    assert_eq!(about(&after, "image"), ["background.end"], "{after:?}");
    assert_eq!(about(&after, "gitleaks").last(), Some(&"background.end"), "{after:?}");
}

#[test]
fn a_build_that_fails_ends_its_activity_and_the_jobs() {
    let lab = repo();
    let docker = FakeDocker { build: Some((1, "ERROR: failed to solve: boom\n".to_owned())), ..FakeDocker::default() };
    let (mut p, _, _) = plugin_docker(&lab, json!({ "semgrep": true }), &[], docker);
    take_sent();

    call(&mut p, "scan", start("semgrep")).unwrap();
    for _ in 0..4 {
        tick(&mut p);
    }
    let all = sent();

    assert_eq!(about(&all, "image"), ["background.begin", "background.end"], "{all:?}");
    assert_eq!(about(&all, "semgrep").last(), Some(&"background.end"), "{all:?}");
}

#[test]
fn the_history_is_shown_while_a_scan_reads_it_and_never_past_the_scan() {
    let lab = repo();
    write(&lab, "a.txt", "one\n");
    commit_all(&lab);
    write(&lab, "a.txt", "two\n");
    commit_all(&lab);
    // No time to read: the pass stays under way, yet nothing reads on once the scan answered.
    let mut out_of_time = plugin_with_budget(&lab, std::time::Duration::ZERO);
    take_sent();
    call(&mut out_of_time, "scan", json!({})).unwrap();
    let waiting = sent();
    assert_eq!(about(&waiting, "history"), ["background.begin", "background.end"], "{waiting:?}");
    assert_eq!(waiting[0].1["label"], "Reading the Git history");
    assert_eq!((&waiting[0].1["detail"], &waiting[0].1["progress"]), (&json!("0 of 3 commits"), &json!(0.0)));

    // Read to its end: shown, then ended; with nothing new to read, not shown at all.
    let mut p = plugin_with_budget(&lab, crate::history::BUDGET);
    call(&mut p, "scan", json!({})).unwrap();
    assert_eq!(about(&sent(), "history"), ["background.begin", "background.end"]);
    call(&mut p, "scan", json!({})).unwrap();
    assert!(about(&sent(), "history").is_empty());
}
