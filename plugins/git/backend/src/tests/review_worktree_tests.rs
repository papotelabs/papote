//! What a worktree started from (`worktrees`' `base`), and the review of a worktree other than the
//! one looked at: a source naming it by `folder`, a slug checked against the worktrees git lists.

use serde_json::{Value, json};

use super::finish_tests::{lab, worktree};
use super::{TempDir, handler, plugin, sh, write};

fn row(p: &mut super::Rig) -> Value {
    let answer = handler(p, "worktrees", json!({})).unwrap();
    answer["worktrees"].as_array().unwrap().iter().find(|w| w["slug"] == "fix").unwrap().clone()
}

/// Rewrites the worktree record's entry of `fix` with `edit`.
pub fn edit_record(lab: &TempDir, edit: impl FnOnce(&mut Value)) {
    let path = lab.path().join("data").join("worktrees.json");
    let mut record: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    edit(&mut record["fix"]);
    std::fs::write(&path, serde_json::to_vec(&record).unwrap()).unwrap();
}

#[test]
fn a_worktree_row_says_the_branch_and_commit_it_started_from() {
    let lab = lab();
    let mut p = plugin(&lab);
    worktree(&mut p, &lab);
    let main = sh(&lab.ws(), &["rev-parse", "main"]);
    assert_eq!(row(&mut p)["base"], json!({ "branch": "main", "commit": main }));

    // A record from before the branch was kept: the commit alone.
    edit_record(&lab, |entry| {
        entry.as_object_mut().unwrap().remove("baseBranch");
    });
    assert_eq!(row(&mut p)["base"], json!({ "branch": null, "commit": main }));

    // A record with no commit says nothing of where it started.
    edit_record(&lab, |entry| {
        entry.as_object_mut().unwrap().remove("base");
    });
    assert_eq!(row(&mut p)["base"], Value::Null);
}

#[test]
fn a_worktree_with_no_record_has_no_base() {
    let lab = lab();
    let mut p = plugin(&lab);
    sh(&lab.ws(), &["worktree", "add", "-q", "-b", "side", "hand"]);
    let answer = handler(&mut p, "worktrees", json!({})).unwrap();
    let hand = answer["worktrees"].as_array().unwrap().iter().find(|w| w["path"] == "hand").unwrap();
    assert!(hand["base"].is_null(), "{hand}");
}

fn states(answer: &Value) -> Vec<&str> {
    answer["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect()
}

#[test]
fn a_folder_source_names_any_worktree_by_its_slug() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    write(&wt, "w.txt", "in the worktree\n");
    // The call looks at the main checkout, which has no change: the source reaches the worktree.
    let source = json!({ "kind": "folder", "base": "main", "folder": "fix" });
    let a = handler(&mut p, "review.open", json!({ "source": source })).unwrap();
    assert_eq!((a["key"].clone(), states(&a)), (json!("folder:fix:main"), vec!["w.txt"]), "{a}");
    assert_eq!(a["files"][0]["id"], sh(&wt, &["hash-object", "w.txt"]).as_str());
    let file = handler(&mut p, "review.file", json!({ "source": source, "path": "w.txt" })).unwrap();
    assert_eq!((file["b"]["ref"].clone(), file["added"].clone()), (json!("worktree"), json!(1)), "{file}");
    let marked = handler(&mut p, "review.mark", json!({ "source": source, "path": "w.txt", "reviewed": true })).unwrap();
    assert_eq!(marked["key"], "folder:fix:main");
    let main = handler(&mut p, "review.open", json!({ "source": { "kind": "folder", "base": "main" } })).unwrap();
    assert!(states(&main).is_empty() && main["key"] == "folder::main", "{main}");
    // The call's own `folder` may repeat the slug, never contradict it.
    let same = handler(&mut p, "review.open", json!({ "source": source, "folder": "fix" })).unwrap();
    assert_eq!(states(&same), ["w.txt"]);
    let other = handler(&mut p, "review.open", json!({ "source": source, "folder": "other" }));
    assert!(other.unwrap_err().contains("different worktrees"));
}

#[test]
fn a_branches_source_may_include_the_uncommitted_changes_of_its_worktree() {
    let lab = lab();
    let mut p = plugin(&lab);
    let wt = worktree(&mut p, &lab);
    write(&wt, "w.txt", "uncommitted\n");
    let source = json!({ "kind": "branches", "base": "main", "head": "papote/fix", "uncommitted": true, "folder": "fix" });
    let a = handler(&mut p, "review.open", json!({ "source": source })).unwrap();
    assert_eq!((a["key"].clone(), states(&a)), (json!("branches:main...papote/fix+uncommitted:fix"), vec!["w.txt"]), "{a}");
    // Without the flag the same two refs have no change: the file is not committed.
    let plain = json!({ "kind": "branches", "base": "main", "head": "papote/fix", "folder": "fix" });
    assert!(states(&handler(&mut p, "review.open", json!({ "source": plain })).unwrap()).is_empty());
    // A head that is not what the worktree has checked out cannot carry its uncommitted changes.
    let elsewhere = json!({ "kind": "branches", "base": "main", "head": "main", "uncommitted": true, "folder": "fix" });
    // The worktree's branch moves on, so `main` is no longer its HEAD.
    write(&wt, "c.txt", "c\n");
    sh(&wt, &["add", "-A"]);
    sh(&wt, &["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "commit", "-q", "-m", "More"]);
    let refused = handler(&mut p, "review.open", json!({ "source": elsewhere })).unwrap();
    assert_eq!((refused["state"].clone(), refused["reason"].clone()), (json!("refused"), json!("head-not-checked-out")), "{refused}");
}

#[test]
fn an_unknown_or_hostile_slug_is_refused() {
    let lab = lab();
    let mut p = plugin(&lab);
    worktree(&mut p, &lab);
    let outside = lab.path().display().to_string();
    for slug in ["..", "../fix", "fix/..", "/etc", outside.as_str(), "C:\\Windows", ".papote/work/fix", "FIX", ""] {
        for method in ["review.open", "review.file", "review.mark"] {
            let source = json!({ "kind": "folder", "base": "main", "folder": slug });
            let params = json!({ "source": source, "path": "a.txt", "reviewed": true });
            assert!(handler(&mut p, method, params).is_err(), "{method} {slug:?}");
        }
    }
    // A worktree's name git lists no worktree for (it was removed since the link was made) is an
    // answer the screen draws, in the review's own handlers; nothing is read from the main checkout.
    for method in ["review.open", "review.file", "review.mark"] {
        let source = json!({ "kind": "branches", "base": "main", "head": "papote/nope", "uncommitted": true, "folder": "nope" });
        let answer = handler(&mut p, method, json!({ "source": source, "path": "a.txt", "reviewed": true })).unwrap();
        assert_eq!(answer["state"], "worktree-gone", "{method}");
        assert!(answer["message"].as_str().unwrap().starts_with("the worktree .papote/work/nope was removed"), "{answer}");
        assert!(answer.get("files").is_none() && answer.get("patch").is_none(), "{answer}");
    }
    let other = handler(&mut p, "file", json!({ "folder": "nope", "path": "a.txt", "side": "unstaged" }));
    assert!(other.unwrap_err().contains("there is no worktree .papote/work/nope"), "any other handler still refuses");
    let wrong = handler(&mut p, "review.open", json!({ "source": { "kind": "folder", "base": "main", "folder": 7 } }));
    assert!(wrong.unwrap_err().contains("source.folder must be"));
}
