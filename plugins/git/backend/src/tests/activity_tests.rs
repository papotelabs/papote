//! What Git tells the status bar's tray (`activity.rs`): the runs that wait on a remote, and a
//! worktree being made, are shown while they run and ended however they end, the last one's
//! duration being the next one's estimate.

use papote_plugin_sdk::background::take_sent;
use serde_json::{Value, json};

use super::branch_tests::with_remote;
use super::push_tests::{github, with_github};
use super::{handler, plugin, repo, sh};

/// The `background.*` notifications sent on this thread since the last read: method and params.
fn sent() -> Vec<(String, Value)> {
    let read = |line: &String| {
        let message: Value = serde_json::from_str(line).unwrap();
        (message["method"].as_str().unwrap().to_owned(), message["params"].clone())
    };
    take_sent().iter().map(read).collect()
}

fn methods(sent: &[(String, Value)]) -> Vec<&str> {
    sent.iter().map(|(method, _)| method.as_str()).collect()
}

#[test]
fn a_fetch_is_shown_while_it_runs_and_its_duration_is_the_next_ones_estimate() {
    let lab = with_remote();
    let mut p = plugin(&lab);
    take_sent();
    assert_eq!(handler(&mut p, "fetch", json!({})).unwrap()["ok"], true);
    let first = sent();
    assert_eq!(methods(&first), ["background.begin", "background.end"], "{first:?}");
    assert_eq!(first[0].1["label"], "Fetching origin");
    assert!(first[0].1.get("estimate").is_none(), "{first:?}");
    assert_eq!(first[1].1["id"], first[0].1["id"]);
    handler(&mut p, "fetch", json!({})).unwrap();
    let again = sent();
    assert!(again[0].1["estimate"]["remainingMs"].is_u64(), "{again:?}");
}

#[test]
fn a_fetch_that_fails_ends_its_activity_and_gives_no_estimate() {
    let lab = with_remote();
    let ws = lab.ws();
    sh(&ws, &["remote", "set-url", "origin", "../nowhere"]);
    let mut p = plugin(&lab);
    take_sent();
    assert_eq!(handler(&mut p, "fetch", json!({})).unwrap()["reason"], "bad-remote");
    assert_eq!(methods(&sent()), ["background.begin", "background.end"]);
    handler(&mut p, "fetch", json!({})).unwrap();
    assert!(sent()[0].1.get("estimate").is_none());
    // Refused before git reaches a remote: nothing to show.
    sh(&ws, &["remote", "remove", "origin"]);
    assert_eq!(handler(&mut p, "fetch", json!({})).unwrap()["reason"], "no-remote");
    assert!(sent().is_empty());
}

#[test]
fn a_push_and_a_pull_name_the_branch_and_the_remote() {
    let lab = with_github();
    let mut p = github(&lab);
    take_sent();
    assert_eq!(handler(&mut p, "push", json!({ "setUpstream": true })).unwrap()["ok"], true);
    let push = sent();
    assert_eq!(methods(&push), ["background.begin", "background.end"], "{push:?}");
    assert_eq!(push[0].1["label"], "Pushing main to origin");
    assert_eq!(handler(&mut p, "pull", json!({})).unwrap()["ok"], true);
    let pull = sent();
    assert_eq!(methods(&pull), ["background.begin", "background.end"], "{pull:?}");
    assert_eq!(pull[0].1["label"], "Pulling origin/main");
}

#[test]
fn a_worktree_being_made_is_shown_under_its_name() {
    let lab = repo();
    let mut p = plugin(&lab);
    take_sent();
    let params = json!({ "conversation": "c_1", "title": "Fix the runner", "workspaceFolder": "ignored" });
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "worktree.create", "params": params });
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();
    assert_eq!(answer["result"]["path"], ".papote/work/fix-the-runner", "{answer}");
    let made = sent();
    assert_eq!(methods(&made), ["background.begin", "background.end"], "{made:?}");
    assert_eq!(made[0].1["label"], "Creating the worktree fix-the-runner");
}
