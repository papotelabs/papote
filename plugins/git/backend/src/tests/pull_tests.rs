//! `pull` (`pull.rs`): a fetch of the upstream's remote, then a fast-forward, a merge or a
//! rebase onto it. The remote is the bare folder `push_tests.rs` stands in for github.com.

use serde_json::{Value, json};

use super::branch_tests::commit;
use super::push_tests::{bare, github, with_github};
use super::{TempDir, handler, sh};

fn refused<'a>(answer: &'a Value, reason: &str) -> &'a str {
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some(reason)), "{answer}");
    answer["message"].as_str().unwrap()
}

/// A workspace whose main tracks the remote's, and another clone that pushed a commit to it:
/// answers the other clone's HEAD.
fn theirs_pushed(lab: &TempDir, file: &str, text: &str) -> String {
    sh(lab.path(), &["clone", "-q", "bare.git", "other"]);
    let other = lab.path().join("other");
    commit(&other, file, text, "Theirs");
    sh(&other, &["push", "-q", "origin", "main"]);
    sh(&other, &["rev-parse", "HEAD"])
}

fn published(lab: &TempDir) -> super::Rig {
    let mut p = github(lab);
    assert_eq!(handler(&mut p, "push", json!({ "setUpstream": true })).unwrap()["ok"], true);
    p
}

#[test]
fn pull_fast_forwards_a_branch_with_no_commit_of_its_own() {
    let lab = with_github();
    let ws = lab.ws();
    let mut p = published(&lab);
    let theirs = theirs_pushed(&lab, "b.txt", "theirs\n");
    let answer = handler(&mut p, "pull", json!({})).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!((answer["pulled"].as_u64(), answer["made"].as_str(), answer["upstream"].as_str()), (Some(1), Some("fast-forward"), Some("origin/main")));
    assert_eq!(sh(&ws, &["rev-parse", "HEAD"]), theirs);
    assert_eq!(answer["list"]["branch"], "main");
    // Nothing more to pull: it says so, and a merge mode with nothing of its own fast-forwards too.
    let again = handler(&mut p, "pull", json!({ "mode": "merge" })).unwrap();
    assert_eq!((again["ok"].as_bool(), again["upToDate"].as_bool()), (Some(true), Some(true)), "{again}");
}

#[test]
fn pull_of_diverged_branches_merges_or_rebases_as_asked() {
    let lab = with_github();
    let ws = lab.ws();
    let mut p = published(&lab);
    let theirs = theirs_pushed(&lab, "b.txt", "theirs\n");
    commit(&ws, "c.txt", "mine\n", "Mine");
    let answer = handler(&mut p, "pull", json!({ "mode": "ff-only" })).unwrap();
    let message = refused(&answer, "diverged");
    assert!(message.contains("merge or rebase"), "{message}");
    // A merge commit needs an author.
    refused(&handler(&mut p, "pull", json!({ "mode": "merge" })).unwrap(), "no-identity");
    sh(&ws, &["config", "user.name", "Ada"]);
    sh(&ws, &["config", "user.email", "ada@example.com"]);
    let answer = handler(&mut p, "pull", json!({ "mode": "rebase" })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["made"].as_str()), (Some(true), Some("rebase")), "{answer}");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD~1"]), theirs);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Mine");
    // Diverged again: this time merged.
    sh(&ws, &["push", "-q", bare(&lab).to_str().unwrap(), "main:main"]);
    let other = lab.path().join("other");
    sh(&other, &["pull", "-q", "--ff-only"]);
    commit(&other, "d.txt", "more\n", "More");
    sh(&other, &["push", "-q", "origin", "main"]);
    let more = sh(&other, &["rev-parse", "HEAD"]);
    commit(&ws, "e.txt", "mine again\n", "Mine again");
    let answer = handler(&mut p, "pull", json!({ "mode": "merge" })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["made"].as_str()), (Some(true), Some("merge")), "{answer}");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD^2"]), more);
}

#[test]
fn pull_stops_on_conflicts_with_the_merge_in_progress() {
    let lab = with_github();
    let ws = lab.ws();
    sh(&ws, &["config", "user.name", "Ada"]);
    sh(&ws, &["config", "user.email", "ada@example.com"]);
    let mut p = published(&lab);
    theirs_pushed(&lab, "a.txt", "theirs\n");
    commit(&ws, "a.txt", "mine\n", "Mine");
    let answer = handler(&mut p, "pull", json!({ "mode": "merge" })).unwrap();
    refused(&answer, "conflicts");
    assert_eq!(answer["files"], json!(["a.txt"]));
    // Another pull waits for the merge to end.
    refused(&handler(&mut p, "pull", json!({ "mode": "merge" })).unwrap(), "operation");
}

#[test]
fn pull_refuses_a_branch_that_tracks_nothing_and_a_mode_it_does_not_know() {
    let lab = with_github();
    let mut p = github(&lab);
    refused(&handler(&mut p, "pull", json!({})).unwrap(), "no-upstream");
    assert!(handler(&mut p, "pull", json!({ "mode": "octopus" })).unwrap_err().contains("mode"));
    assert!(handler(&mut p, "pull", json!({ "force": true })).unwrap_err().contains("unknown argument"));
}
