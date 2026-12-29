//! A review of one commit, as the History opens it: against its first parent, or against git's
//! empty tree for the repository's first commit, with the commit's facts in `review.open`'s answer.

use serde_json::{Value, json};

use super::{handler, plugin, repo, sh, write};
use crate::compare::{EMPTY_TREES, empty_tree_for, is_empty_tree};

fn open(p: &mut super::Rig, base: &str, head: &str) -> Value {
    handler(p, "review.open", json!({ "source": { "kind": "branches", "base": base, "head": head } })).unwrap()
}

fn paths(answer: &Value) -> Vec<String> {
    answer["files"].as_array().unwrap().iter().map(|f| format!("{} {}", f["letter"].as_str().unwrap(), f["path"].as_str().unwrap())).collect()
}

#[test]
fn the_empty_tree_is_known_in_both_hash_formats() {
    assert!(EMPTY_TREES.iter().all(|id| is_empty_tree(id) && crate::compare::commit_id(id).is_ok()) && !is_empty_tree("HEAD"));
    assert_eq!(empty_tree_for(&"a".repeat(64)), EMPTY_TREES[1]);
    assert_eq!(empty_tree_for(&"a".repeat(40)), EMPTY_TREES[0]);
}

#[test]
fn a_commit_against_its_parent_answers_its_facts() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    sh(&ws, &["add", "b.txt"]);
    sh(&ws, &["commit", "-q", "-m", "Add b", "-m", "Because b was missing."]);
    let (head, parent) = (sh(&ws, &["rev-parse", "HEAD"]), sh(&ws, &["rev-parse", "HEAD^"]));
    let mut p = plugin(&lab);
    let answer = open(&mut p, &parent, &head);
    assert_eq!(paths(&answer), ["A b.txt"], "{answer}");
    let commit = &answer["commit"];
    assert_eq!((commit["hash"].as_str(), commit["short"].as_str()), (Some(head.as_str()), Some(&head[..7])));
    assert_eq!((commit["subject"].as_str(), commit["body"].as_str(), commit["author"].as_str()), (Some("Add b"), Some("Because b was missing."), Some("Ada")));
    assert_eq!(commit["parents"], json!([parent]));
    assert!(commit["date"].as_str().unwrap().starts_with("2026-11-20T10:00:00"), "{commit}");
    // Two refs, or a hash against what is not its parent, are no one commit.
    assert!(open(&mut p, "main", &head).get("commit").is_none());
    assert!(open(&mut p, &head, &parent).get("commit").is_none());
}

#[test]
fn the_first_commit_opens_against_the_empty_tree() {
    let lab = repo();
    let ws = lab.ws();
    let first = sh(&ws, &["rev-parse", "HEAD"]);
    let empty = empty_tree_for(&first);
    let mut p = plugin(&lab);
    let answer = open(&mut p, empty, &first);
    assert_eq!(answer["state"], "ok", "{answer}");
    assert_eq!(paths(&answer), ["A a.txt"]);
    assert_eq!((answer["mergeBase"].as_str(), answer["added"].as_u64()), (Some(empty), Some(3)));
    assert_eq!((answer["commit"]["subject"].as_str(), answer["commit"]["parents"].clone()), (Some("First"), json!([])));
    let source = json!({ "kind": "branches", "base": empty, "head": first });
    let file = handler(&mut p, "review.file", json!({ "source": source, "path": "a.txt" })).unwrap();
    assert_eq!((file["a"]["ref"].as_str(), file["b"]["ref"].as_str(), file["added"].as_u64()), (Some("empty"), Some("commit"), Some(3)), "{file}");
    let marked = handler(&mut p, "review.mark", json!({ "source": source, "path": "a.txt", "reviewed": true })).unwrap();
    assert_eq!(marked["review"], "reviewed", "{marked}");
    // The empty tree is a base only, never a head.
    assert_eq!(open(&mut p, &first, empty)["state"], "missing-ref");
}

#[test]
fn a_merge_is_shown_against_its_first_parent() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "side"]);
    write(&ws, "side.txt", "side\n");
    sh(&ws, &["add", "side.txt"]);
    sh(&ws, &["commit", "-q", "-m", "Side"]);
    sh(&ws, &["checkout", "-q", "main"]);
    write(&ws, "main.txt", "main\n");
    sh(&ws, &["add", "main.txt"]);
    sh(&ws, &["commit", "-q", "-m", "Main"]);
    sh(&ws, &["merge", "-q", "--no-ff", "-m", "Merge side", "side"]);
    let (merge, first) = (sh(&ws, &["rev-parse", "HEAD"]), sh(&ws, &["rev-parse", "HEAD^1"]));
    let answer = open(&mut plugin(&lab), &first, &merge);
    assert_eq!(paths(&answer), ["A side.txt"], "{answer}");
    assert_eq!(answer["commit"]["parents"].as_array().unwrap().len(), 2);
}
