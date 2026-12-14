//! **End and merge into the current branch** through the protocol on real temporary repositories
//! (wiki: Git plugin › End and merge): a squash taking the uncommitted files, a merge commit, a
//! rebase, and the refusals, after which the main checkout is byte for byte as it was.

use std::path::Path;

use serde_json::json;

use super::branch_tests::commit;
use super::finish_tests::{blockers, branches, end, ended, lab, option, plan, record, refused, worktree};
use super::{plugin, sh, write};

/// The main checkout as it stands: HEAD, the status and every file's bytes outside `.git`
/// and `.papote`.
fn snapshot(ws: &Path) -> (String, String, Vec<(String, Vec<u8>)>) {
    fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            if name == ".git" || name == ".papote" {
                continue;
            }
            if path.is_dir() {
                walk(&path, base, out);
            } else {
                out.push((path.strip_prefix(base).unwrap().display().to_string(), std::fs::read(&path).unwrap()));
            }
        }
    }
    let mut files = Vec::new();
    walk(ws, ws, &mut files);
    files.sort();
    (sh(ws, &["rev-parse", "HEAD"]), sh(ws, &["status", "--porcelain"]), files)
}

#[test]
fn a_squash_takes_the_uncommitted_files_into_its_one_commit() {
    let lab = lab();
    let ws = lab.ws();
    let base = sh(&ws, &["rev-parse", "HEAD"]);
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    let plan = plan(&mut p, "merge", json!({}));
    assert!(blockers(&plan).is_empty(), "{plan}");
    assert_eq!(option(&plan, "how").unwrap()["value"], "squash");
    assert_eq!(option(&plan, "how").unwrap()["choices"].as_array().unwrap().len(), 3);
    assert!(option(&plan, "commitMessage").is_none(), "a squash has one message field");
    let draft = option(&plan, "message").unwrap()["value"].as_str().unwrap().to_owned();
    assert!(draft.starts_with("Fix\n\nCommits:\n- ") && draft.contains("Add b") && draft.contains("Uncommitted files:\n- c.txt"), "{draft}");
    let summary = plan["summary"].as_str().unwrap();
    assert!(summary.contains("`main`") && summary.contains("go into the squash commit"), "{summary}");

    let message = ended(&end(&mut p, "merge", json!({ "message": "Fix it\n\nPapote-Conversation: c_1" })));
    assert!(message.contains("into main") && message.contains("squash"), "{message}");
    assert_eq!(sh(&ws, &["rev-list", "--count", &format!("{base}..HEAD")]), "1");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD^"]), base);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s|%an"]), "Fix it|Ada");
    assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "b\n");
    assert_eq!(std::fs::read_to_string(ws.join("c.txt")).unwrap(), "c\n");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
    assert!(!folder.exists());
    assert_eq!(branches(&ws), "");
    assert!(record(&lab).get("fix").is_none());
}

#[test]
fn a_clean_squash_keeps_the_persons_unrelated_changes_in_the_main_checkout() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&ws, "a.txt", "mine\n");
    ended(&end(&mut p, "merge", json!({ "message": "Add b" })));
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "mine\n");
    assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "b\n");
}

#[test]
fn a_merge_commit_has_both_parents_and_commits_the_files_first() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    write(&folder, "c.txt", "c\n");
    commit(&ws, "d.txt", "d\n", "Main moves on");
    let main = sh(&ws, &["rev-parse", "HEAD"]);
    let plan = plan(&mut p, "merge", json!({ "how": "merge" }));
    assert!(option(&plan, "commitMessage").is_some() && option(&plan, "message").is_some(), "{plan}");
    ended(&end(&mut p, "merge", json!({ "how": "merge", "message": "Merge the fix", "commitMessage": "Add c" })));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Merge the fix");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD^1"]), main);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s", "HEAD^2"]), "Add c");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s", "HEAD^2^"]), "Add b");
    assert!(ws.join("c.txt").exists() && ws.join("d.txt").exists());
    assert_eq!(branches(&ws), "");
}

#[test]
fn a_rebase_replays_the_commits_onto_the_target_and_fast_forwards_it() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    commit(&ws, "d.txt", "d\n", "Main moves on");
    let main = sh(&ws, &["rev-parse", "HEAD"]);
    let plan = plan(&mut p, "merge", json!({ "how": "rebase" }));
    assert!(option(&plan, "message").is_none(), "a rebase keeps its commits: {plan}");
    ended(&end(&mut p, "merge", json!({ "how": "rebase" })));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD^"]), main);
    assert_eq!(sh(&ws, &["rev-list", "--merges", "--count", "HEAD"]), "0");
}

/// A worktree whose commit and the main checkout's both change `a.txt`'s first line.
fn conflicting() -> (super::TempDir, super::Rig, std::path::PathBuf) {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "a.txt", "theirs\ntwo\nthree\n", "Theirs");
    commit(&ws, "a.txt", "ours\ntwo\nthree\n", "Ours");
    write(&ws, "notes.txt", "uncommitted, mine\n");
    (lab, p, folder)
}

#[test]
fn a_rebase_that_conflicts_is_aborted_and_leaves_both_checkouts_as_they_were() {
    let (lab, mut p, folder) = conflicting();
    let ws = lab.ws();
    write(&folder, "c.txt", "c\n");
    let before = snapshot(&ws);
    let message = refused(&end(&mut p, "merge", json!({ "how": "rebase", "commitMessage": "Add c" })), "conflicts");
    assert!(message.contains("a.txt") && message.contains("aborted") && message.contains("committed first"), "{message}");
    assert_eq!(snapshot(&ws), before, "the main checkout is untouched");
    assert_eq!(sh(&folder, &["log", "-1", "--format=%s"]), "Add c", "the commit first stays on the branch");
    assert_eq!(sh(&folder, &["status", "--porcelain"]), "");
    assert!(!lab.ws().join(".git").join("worktrees").join("fix").join("rebase-merge").exists());
    assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "theirs\ntwo\nthree\n");
    assert_eq!(branches(&ws), "papote/fix");
}

#[test]
fn a_squash_or_merge_that_conflicts_changes_nothing() {
    let (lab, mut p, folder) = conflicting();
    let ws = lab.ws();
    let before = snapshot(&ws);
    let tip = sh(&folder, &["rev-parse", "HEAD"]);
    for how in ["squash", "merge"] {
        let answer = end(&mut p, "merge", json!({ "how": how, "message": "Fix" }));
        let message = refused(&answer, "conflicts");
        assert!(message.contains("a.txt"), "{message}");
        assert_eq!(answer["files"], json!(["a.txt"]));
        assert_eq!(snapshot(&ws), before, "{how}");
        assert_eq!(sh(&folder, &["rev-parse", "HEAD"]), tip);
    }
}

#[test]
fn a_fast_forward_that_would_overwrite_the_persons_changes_is_refused() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "a.txt", "theirs\ntwo\nthree\n", "Theirs");
    write(&ws, "a.txt", "mine, not committed\n");
    let before = snapshot(&ws);
    let answer = end(&mut p, "merge", json!({ "message": "Fix" }));
    let message = refused(&answer, "overwrite");
    assert!(message.contains("a.txt"), "{message}");
    assert_eq!(snapshot(&ws), before);
    assert!(folder.exists());
}

#[test]
fn nothing_to_merge_no_target_and_a_moved_target_are_refused() {
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    assert_eq!(blockers(&plan(&mut p, "merge", json!({}))), ["nothing-to-merge"]);
    refused(&end(&mut p, "merge", json!({ "message": "x" })), "nothing-to-merge");

    commit(&folder, "b.txt", "b\n", "Add b");
    refused(&end(&mut p, "merge", json!({ "message": "  " })), "empty-message");
    // The plan named main; the person switches to another branch before confirming.
    plan(&mut p, "merge", json!({}));
    sh(&ws, &["switch", "-q", "-c", "dev"]);
    refused(&end(&mut p, "merge", json!({ "message": "Add b" })), "target-moved");
    assert_eq!(sh(&ws, &["rev-parse", "dev"]), sh(&ws, &["rev-parse", "main"]));

    sh(&ws, &["switch", "-q", "--detach"]);
    assert!(blockers(&plan(&mut p, "merge", json!({}))).contains(&"no-target"));
    refused(&end(&mut p, "merge", json!({ "message": "Add b" })), "no-target");
    assert!(folder.exists());
}

#[test]
fn the_setting_preselects_how_and_the_plan_names_the_current_branch() {
    let lab = lab();
    let ws = lab.ws();
    sh(&ws, &["switch", "-q", "-c", "develop"]);
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    let message =
        json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": ["worktreeMerge"], "settings": { "worktreeMerge": "rebase" } } });
    p.handle(&message.to_string());
    let plan = plan(&mut p, "merge", json!({}));
    assert_eq!(option(&plan, "how").unwrap()["value"], "rebase", "{plan}");
    assert!(plan["summary"].as_str().unwrap().contains("`develop`"));
    ended(&end(&mut p, "merge", json!({})));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s", "develop"]), "Add b");
    assert_eq!(sh(&ws, &["rev-parse", "main"]), sh(&ws, &["rev-parse", "develop^"]));
}

/// An ignored file of the worktree held open without sharing delete (a dev server's log) stops
/// its removal on Windows: the merge is done, and pressing the action again finishes the removal.
#[cfg(windows)]
#[test]
fn a_removal_that_failed_after_the_merge_is_finished_by_a_retry() {
    use std::os::windows::fs::OpenOptionsExt;
    let lab = lab();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let folder = worktree(&mut p, &lab);
    commit(&folder, "b.txt", "b\n", "Add b");
    std::fs::write(ws.join(".git").join("info").join("exclude"), "/.papote/work/\n*.log\n").unwrap();
    write(&folder, "server.log", "running\n");
    let held = std::fs::OpenOptions::new().read(true).share_mode(0).open(folder.join("server.log")).unwrap();
    let message = refused(&end(&mut p, "merge", json!({ "message": "Add b" })), "remove-failed");
    assert!(message.starts_with("Merged papote/fix into main"), "{message}");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "Add b");
    assert_eq!(record(&lab)["fix"]["merged"], true);
    drop(held);
    let message = ended(&end(&mut p, "merge", json!({ "message": "Add b" })));
    assert!(message.contains("already"), "{message}");
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), "2", "no second commit");
    assert_eq!(branches(&ws), "");
}
