//! The started reviews (`review_started.rs`): a review's key read back into its source, and
//! `review.started` on a real repository: newest mark first, an empty or unknown review left out,
//! one whose worktree or ref is gone left out, a real mark listed, a repository with no commit
//! answered, a marks' file that cannot be read said and never written over.

use serde_json::{Value, json};

use super::finish_tests::{lab, worktree};
use super::{handler, plugin, sh, write};
use crate::review_started::{STARTED_MAX, source_of_key};

fn started(p: &mut super::Rig) -> Value {
    handler(p, "review.started", json!({})).unwrap()
}

fn keys(answer: &Value) -> Vec<&str> {
    answer["reviews"].as_array().unwrap().iter().map(|r| r["key"].as_str().unwrap()).collect()
}

#[test]
fn a_key_names_its_source_back() {
    let cases = [
        ("pr:12", json!({ "kind": "pr", "number": 12 })),
        ("pr:12:dev", json!({ "kind": "pr", "number": 12, "base": "dev" })),
        ("branches:main...feature", json!({ "kind": "branches", "base": "main", "head": "feature" })),
        ("branches:dev...papote/fix+uncommitted:fix", json!({ "kind": "branches", "base": "dev", "head": "papote/fix", "uncommitted": true, "folder": "fix" })),
        ("branches:dev...x+uncommitted:", json!({ "kind": "branches", "base": "dev", "head": "x", "uncommitted": true })),
        ("folder::main", json!({ "kind": "folder", "base": "main" })),
        ("folder:fix:origin/dev", json!({ "kind": "folder", "base": "origin/dev", "folder": "fix" })),
    ];
    for (key, source) in cases {
        assert_eq!(source_of_key(key), Some(source), "{key}");
    }
    for key in [
        "pr:0",
        "pr:x",
        "pr:3:a b",
        "branches:main",
        "branches:...x",
        "folder:Bad Slug:main",
        "folder:fix:",
        "other:1",
        "branches:a...b+uncommitted:Not A Slug",
    ] {
        assert_eq!(source_of_key(key), None, "{key}");
    }
}

#[test]
fn nothing_is_started_before_a_mark() {
    let lab = lab();
    let mut p = plugin(&lab);
    assert_eq!(started(&mut p), json!({ "state": "ok", "reviews": [], "more": false }));
}

#[test]
fn the_started_reviews_come_newest_first_and_those_gone_are_left_out() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    worktree(&mut p, &lab);
    sh(&ws, &["branch", "feature"]);
    let record = json!({
        "version": 1,
        "reviews": {
            "branches:main...feature": { "files": { "a.txt": { "id": "x", "at": 100 }, "b.txt": { "id": "y", "at": 300 } } },
            "folder:fix:main": { "files": { "w.txt": { "id": "z", "at": 200 } }, "kept": "an unknown field" },
            "folder:gone:main": { "files": { "q.txt": { "id": "z", "at": 400 } } },
            "branches:main...no-such-branch": { "files": { "q.txt": { "id": "z", "at": 500 } } },
            "pr:7": { "files": { "p.txt": { "id": "z" } } },
            "branches:main...feature+uncommitted:": { "files": {} },
            "junk": { "files": { "q.txt": { "id": "z", "at": 600 } } },
        },
    });
    std::fs::write(ws.join(".git/papote-review.json"), serde_json::to_vec(&record).unwrap()).unwrap();
    let answer = started(&mut p);
    assert_eq!(keys(&answer), ["branches:main...feature", "folder:fix:main", "pr:7"], "{answer}");
    let first = &answer["reviews"][0];
    assert_eq!(first["source"], json!({ "kind": "branches", "base": "main", "head": "feature" }));
    assert_eq!((first["viewed"].clone(), first["last"].clone()), (json!(2), json!({ "path": "b.txt", "at": 300 })));
    // A mark with no time has no time said.
    assert_eq!(answer["reviews"][2]["last"], json!({ "path": "p.txt", "at": null }));
    assert_eq!(answer["more"], false);
}

#[test]
fn a_mark_kept_makes_its_review_started() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    write(&ws, "n.txt", "new\n");
    let source = json!({ "kind": "folder", "base": "main" });
    assert_eq!(handler(&mut p, "review.mark", json!({ "source": source, "path": "n.txt", "reviewed": true })).unwrap()["state"], "ok");
    let answer = started(&mut p);
    assert_eq!(keys(&answer), ["folder::main"]);
    assert_eq!(answer["reviews"][0]["source"], source);
    assert!(answer["reviews"][0]["last"]["at"].as_u64().is_some_and(|at| at > 0));
    assert!(handler(&mut p, "review.started", json!({ "x": 1 })).is_err(), "it takes no argument");
}

#[test]
fn a_repository_with_no_commit_has_nothing_started() {
    let empty = super::TempDir::new();
    sh(&empty.ws(), &["init", "-q"]);
    let mut p = plugin(&empty);
    assert_eq!(started(&mut p), json!({ "state": "ok", "reviews": [], "more": false }));
    // The other review calls still need a commit.
    let open = handler(&mut p, "review.open", json!({ "source": { "kind": "folder", "base": "main" } })).unwrap();
    assert_eq!(open["reason"], "no-commits", "{open}");
}

#[test]
fn a_marks_file_that_cannot_be_read_is_said_and_never_written_over() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    write(&ws, "n.txt", "new\n");
    let file = ws.join(".git/papote-review.json");
    let source = json!({ "kind": "folder", "base": "main" });
    for broken in ["{ not json", "[1, 2]", r#"{ "reviews": [] }"#] {
        std::fs::write(&file, broken).unwrap();
        let why = handler(&mut p, "review.started", json!({})).unwrap_err();
        assert!(why.contains("papote-review.json"), "{broken}: {why}");
        let mark = handler(&mut p, "review.mark", json!({ "source": source, "path": "n.txt", "reviewed": true })).unwrap();
        assert_eq!((mark["state"].as_str(), mark["reason"].as_str()), (Some("refused"), Some("not-saved")), "{broken}: {mark}");
        assert!(mark["message"].as_str().unwrap().contains("would lose the marks it holds"), "{mark}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), broken, "the file is left as it was");
    }
    // A file with no `reviews` yet is a first one: the mark is kept.
    std::fs::write(&file, r#"{ "version": 1 }"#).unwrap();
    assert_eq!(handler(&mut p, "review.mark", json!({ "source": source, "path": "n.txt", "reviewed": true })).unwrap()["state"], "ok");
    assert_eq!(keys(&started(&mut p)), ["folder::main"]);
}

#[test]
fn the_list_is_cut_at_its_limit_and_says_so() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let reviews: serde_json::Map<String, Value> =
        (0..=STARTED_MAX).map(|i| (format!("pr:{}", i + 1), json!({ "files": { "a.txt": { "id": "x", "at": 1000 + i } } }))).collect();
    std::fs::write(ws.join(".git/papote-review.json"), serde_json::to_vec(&json!({ "version": 1, "reviews": reviews })).unwrap()).unwrap();
    let answer = started(&mut p);
    assert_eq!(answer["reviews"].as_array().unwrap().len(), STARTED_MAX);
    assert_eq!(answer["more"], true);
    assert_eq!(answer["reviews"][0]["key"], format!("pr:{}", STARTED_MAX + 1));
}
