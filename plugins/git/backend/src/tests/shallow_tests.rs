//! A shallow clone (`git clone --depth`): its oldest commit, whose parent was not fetched, is told
//! apart from a repository's true first commit, in the History, the Review screen and the agent's
//! `git.show` and `git.show_changes`; a true first commit inside the clone still opens against
//! nothing.

use serde_json::{Value, json};

use super::{TempDir, call, handler, plugin, sh, write};
use crate::compare::empty_tree_for;

/// A clone at depth 2 of `main`: A ← B ← C ← M, where M also merges O, a first commit of its own.
/// The clone holds M, C (its parent B not fetched) and O (a true first commit). Answers the lab and
/// the hashes of B, C and O.
fn shallow_lab() -> (TempDir, String, String, String) {
    let lab = TempDir::new();
    let source = lab.path().join("source");
    std::fs::create_dir_all(&source).unwrap();
    sh(&source, &["init", "-q"]);
    for name in ["a", "b", "c"] {
        write(&source, &format!("{name}.txt"), &format!("{name}\n"));
        sh(&source, &["add", "."]);
        sh(&source, &["commit", "-q", "-m", &format!("Add {name}")]);
    }
    sh(&source, &["checkout", "-q", "--orphan", "other"]);
    sh(&source, &["rm", "-q", "-r", "--cached", "."]);
    write(&source, "o.txt", "o\n");
    sh(&source, &["add", "o.txt"]);
    sh(&source, &["commit", "-q", "-m", "Other root"]);
    let other = sh(&source, &["rev-parse", "HEAD"]);
    sh(&source, &["checkout", "-q", "-f", "main"]);
    sh(&source, &["merge", "-q", "--allow-unrelated-histories", "-m", "Merge other", "other"]);
    let (b, c) = (sh(&source, &["rev-parse", "HEAD~2"]), sh(&source, &["rev-parse", "HEAD~1"]));
    let url = format!("file:///{}", source.display().to_string().replace('\\', "/").trim_start_matches('/'));
    sh(lab.path(), &["clone", "-q", "--depth", "2", &url, "ws"]);
    (lab, b, c, other)
}

fn open(p: &mut super::Rig, base: &str, head: &str) -> Value {
    handler(p, "review.open", json!({ "source": { "kind": "branches", "base": base, "head": head } })).unwrap()
}

#[test]
fn the_history_marks_the_commit_whose_parent_was_not_fetched_and_not_a_true_first_commit() {
    let (lab, b, c, other) = shallow_lab();
    let answer = handler(&mut plugin(&lab), "history", json!({})).unwrap();
    let rows = answer["commits"].as_array().unwrap();
    let row = |hash: &str| rows.iter().find(|r| r["hash"] == json!(hash)).cloned().unwrap_or_else(|| panic!("{hash} not in {answer}"));
    assert_eq!((row(&c)["shallow"].clone(), row(&c)["parents"].clone()), (json!(true), json!([b])));
    assert_eq!((row(&other)["shallow"].clone(), row(&other)["parents"].clone()), (Value::Null, json!([])));
}

#[test]
fn a_review_of_that_commit_says_why_its_changes_cannot_be_shown_whatever_its_base() {
    let (lab, b, c, other) = shallow_lab();
    let mut p = plugin(&lab);
    // From the History (its real parent), and from an address written before (the empty tree).
    for base in [b.as_str(), empty_tree_for(&c)] {
        let answer = open(&mut p, base, &c);
        assert_eq!(answer["state"], "shallow", "{answer}");
        let message = answer["message"].as_str().unwrap();
        assert!(message.contains("git fetch --unshallow") && message.contains("fetch from a complete one"), "{answer}");
        assert!(answer.get("files").is_none(), "{answer}");
        assert_eq!((answer["commit"]["subject"].as_str(), answer["commit"]["parents"].clone()), (Some("Add c"), json!([b])));
    }
    // A true first commit inside the clone opens against nothing, its own file added.
    let first = open(&mut p, empty_tree_for(&other), &other);
    assert_eq!((first["state"].as_str(), first["files"][0]["path"].as_str()), (Some("ok"), Some("o.txt")), "{first}");
    assert_eq!(first["commit"]["parents"], json!([]));
}

#[test]
fn the_agents_tools_never_show_the_whole_tree_as_that_commits_changes() {
    let (lab, b, c, other) = shallow_lab();
    let mut p = plugin(&lab);
    let refused = call(&mut p, "show_changes", json!({ "rev": c })).unwrap_err();
    assert!(refused.contains("its parent was not fetched") && refused.contains("a complete one is needed. Show"), "{refused}");
    let shown = call(&mut p, "show", json!({ "rev": c })).unwrap();
    assert_eq!((shown["files"].clone(), shown["patch"].clone(), shown["parents"].clone()), (json!([]), json!(""), json!([b])));
    let note = shown["note"].as_str().unwrap();
    assert!(note.contains("not fetched") && note.contains("the history the remote holds"), "{shown}");
    // A true first commit is still shown, against nothing.
    let first = call(&mut p, "show_changes", json!({ "rev": other })).unwrap();
    assert_eq!(first["files"], 1, "{first}");
    assert_eq!(call(&mut p, "show", json!({ "rev": other })).unwrap()["files"].as_array().unwrap().len(), 1);
}
