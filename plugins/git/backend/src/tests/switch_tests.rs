//! The branch switcher's writes through the protocol, on real temporary repositories: switch,
//! create and track, and each refusal (wiki: Git plugin › The tab and the panes, decision 11).

use serde_json::{Value, json};

use super::branch_tests::{commit, sh_any, with_remote};
use super::{TempDir, handler, plugin, repo, sh, write};
use crate::switch::overwritten;

fn current(ws: &std::path::Path) -> String {
    sh(ws, &["branch", "--show-current"])
}

fn refused(answer: &Value) -> &str {
    assert_eq!(answer["ok"], false, "{answer}");
    answer["reason"].as_str().unwrap()
}

/// A workspace with a branch `other` whose `a.txt` differs from main's.
fn two_branches() -> TempDir {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "other"]);
    commit(&ws, "a.txt", "main's\n", "Main");
    lab
}

#[test]
fn the_files_a_switch_would_overwrite_are_read_from_gits_message() {
    let stderr = "error: Your local changes to the following files would be overwritten by checkout:\n\tf\n\tsrc/g h.rs\nPlease commit your changes or stash them before you switch branches.\nerror: The following untracked working tree files would be overwritten by checkout:\n\tnew\nPlease move or remove them before you switch branches.\nAborting\n";
    assert_eq!(overwritten(stderr), [("f".to_owned(), false), ("src/g h.rs".to_owned(), false), ("new".to_owned(), true)]);
    assert!(overwritten("fatal: something else\n\tx\n").is_empty());
}

#[test]
fn switch_moves_to_a_local_branch_and_answers_the_new_list() {
    let lab = two_branches();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "other" })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["branch"].as_str()), (Some(true), Some("other")), "{answer}");
    assert_eq!(answer["list"]["branch"], "other");
    assert_eq!(current(&ws), "other");
    let again = handler(&mut p, "branch.switch", json!({ "branch": "other" })).unwrap();
    assert_eq!((again["ok"].as_bool(), again["already"].as_bool()), (Some(true), Some(true)));
}

#[test]
fn switch_keeps_changes_that_do_not_collide() {
    let lab = two_branches();
    let ws = lab.ws();
    write(&ws, "notes.txt", "mine\n");
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "other" })).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(std::fs::read_to_string(ws.join("notes.txt")).unwrap(), "mine\n");
}

#[test]
fn switch_is_refused_with_the_files_it_would_overwrite_and_stashes_nothing() {
    let lab = two_branches();
    let ws = lab.ws();
    write(&ws, "a.txt", "unsaved work\n");
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "other" })).unwrap();
    assert_eq!(refused(&answer), "overwrite");
    assert_eq!(answer["files"], json!([{ "path": "a.txt", "untracked": false }]));
    assert_eq!(answer["filesTotal"], 1);
    assert_eq!(answer["list"], Value::Null);
    assert_eq!(current(&ws), "main");
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "unsaved work\n");
    assert_eq!(sh(&ws, &["stash", "list"]), "", "nothing stashed");
}

#[test]
fn switch_is_refused_when_an_untracked_file_would_be_overwritten() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["switch", "-q", "-c", "other"]);
    commit(&ws, "b.txt", "tracked on other\n", "B");
    sh(&ws, &["switch", "-q", "main"]);
    write(&ws, "b.txt", "mine\n");
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "other" })).unwrap();
    assert_eq!(refused(&answer), "overwrite");
    assert_eq!(answer["files"], json!([{ "path": "b.txt", "untracked": true }]));
}

#[test]
fn switch_is_refused_during_a_merge() {
    let lab = two_branches();
    let ws = lab.ws();
    sh(&ws, &["switch", "-q", "other"]);
    commit(&ws, "a.txt", "other's\n", "Other");
    sh_any(&ws, &["merge", "main"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "main" })).unwrap();
    assert_eq!(refused(&answer), "operation");
    assert_eq!(answer["operation"]["kind"], "merge");
    let answer = handler(&mut p, "branch.create", json!({ "name": "rescue" })).unwrap();
    assert_eq!(refused(&answer), "operation");
    assert_eq!(current(&ws), "other");
}

#[test]
fn switch_is_refused_for_a_branch_another_worktree_has() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["worktree", "add", "-q", "-b", "papote/fix-it", ".git/papote-worktrees/fix-it"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.switch", json!({ "branch": "papote/fix-it" })).unwrap();
    assert_eq!(refused(&answer), "elsewhere");
    assert_eq!(answer["worktree"]["slug"], "fix-it");
    assert_eq!(current(&ws), "main");
}

#[test]
fn switch_is_refused_for_a_missing_branch_or_a_bad_name() {
    let lab = repo();
    let mut p = plugin(&lab);
    assert_eq!(refused(&handler(&mut p, "branch.switch", json!({ "branch": "nope" })).unwrap()), "not-found");
    assert_eq!(refused(&handler(&mut p, "branch.switch", json!({ "branch": "--orphan" })).unwrap()), "invalid-name");
    assert_eq!(refused(&handler(&mut p, "branch.switch", json!({ "branch": "@{-1}" })).unwrap()), "invalid-name");
    assert!(handler(&mut p, "branch.switch", json!({})).unwrap_err().contains("branch is required"));
}

#[test]
fn create_makes_a_branch_here_and_brings_the_changes_along() {
    let lab = repo();
    let ws = lab.ws();
    let head = sh(&ws, &["rev-parse", "HEAD"]);
    write(&ws, "a.txt", "work in progress\n");
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.create", json!({ "name": "feature/x" })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["branch"].as_str()), (Some(true), Some("feature/x")), "{answer}");
    assert_eq!(current(&ws), "feature/x");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD"]), head);
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "work in progress\n");
    assert_eq!(answer["list"]["upstream"], Value::Null, "a new branch tracks nothing");
}

#[test]
fn create_refuses_a_bad_or_taken_name() {
    let lab = repo();
    let mut p = plugin(&lab);
    assert_eq!(refused(&handler(&mut p, "branch.create", json!({ "name": "a..b" })).unwrap()), "invalid-name");
    assert_eq!(refused(&handler(&mut p, "branch.create", json!({ "name": "has space" })).unwrap()), "invalid-name");
    assert_eq!(refused(&handler(&mut p, "branch.create", json!({ "name": "main" })).unwrap()), "exists");
}

#[test]
fn create_works_before_the_first_commit() {
    let lab = TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.create", json!({ "name": "start" })).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["list"]["unborn"], true);
    assert_eq!(answer["list"]["branch"], "start");
}

#[test]
fn track_makes_a_local_branch_that_tracks_the_remote_one() {
    let lab = with_remote();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.track", json!({ "ref": "origin/feature" })).unwrap();
    assert_eq!(
        (answer["ok"].as_bool(), answer["branch"].as_str(), answer["upstream"].as_str()),
        (Some(true), Some("feature"), Some("origin/feature")),
        "{answer}"
    );
    assert_eq!(current(&ws), "feature");
    assert_eq!(sh(&ws, &["rev-parse", "--abbrev-ref", "feature@{upstream}"]), "origin/feature");
    assert_eq!(answer["list"]["remote"], json!([]), "origin/feature has its local branch now");
    let again = handler(&mut p, "branch.track", json!({ "ref": "origin/feature" })).unwrap();
    assert_eq!(refused(&again), "exists");
    assert_eq!(again["tracks"], true);
}

#[test]
fn track_takes_another_name_and_refuses_a_missing_ref() {
    let lab = with_remote();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    assert_eq!(refused(&handler(&mut p, "branch.track", json!({ "ref": "origin/nope" })).unwrap()), "not-found");
    assert_eq!(refused(&handler(&mut p, "branch.track", json!({ "ref": "origin/feature", "name": "main" })).unwrap()), "exists");
    let answer = handler(&mut p, "branch.track", json!({ "ref": "origin/feature", "name": "my-feature" })).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(sh(&ws, &["rev-parse", "--abbrev-ref", "my-feature@{upstream}"]), "origin/feature");
    assert!(handler(&mut p, "branch.track", json!({ "ref": "origin/feature", "start": "x" })).unwrap_err().contains("unknown argument"));
}

#[test]
fn track_is_refused_when_it_would_overwrite_changes() {
    let lab = with_remote();
    let ws = lab.ws();
    write(&ws, "f.txt", "mine\n");
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "branch.track", json!({ "ref": "origin/feature" })).unwrap();
    assert_eq!(refused(&answer), "overwrite");
    assert_eq!(answer["files"][0]["path"], "f.txt");
    assert_eq!(current(&ws), "main");
    assert_eq!(sh(&ws, &["branch", "--list", "feature"]), "", "no branch left behind");
}
