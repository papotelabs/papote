//! `worktree.create` and `worktree.resolve`, the core's `conversation.workingFolder` slot, through
//! the protocol on real temporary repositories (wiki: Git plugin › Worktrees), and the slug.

use std::path::Path;

use serde_json::{Value, json};

use super::{Rig, TempDir, handler, plugin, repo, sh, write};
use crate::worktree::{EXCLUDE_LINE, candidate, is_slug, parse_list, slug, slug_of_path};

/// Calls a handler; its result, or Err with the error's `(reason, message)`.
fn call(p: &mut Rig, method: &str, params: Value) -> Result<Value, (String, String)> {
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params });
    let answer: Value = serde_json::from_str(&p.handle(&message.to_string()).unwrap()).unwrap();
    match answer.get("result") {
        Some(result) => Ok(result.clone()),
        None => Err((answer["error"]["data"]["reason"].as_str().unwrap_or_default().to_owned(), answer["error"]["message"].as_str().unwrap().to_owned())),
    }
}

fn create(p: &mut Rig, conversation: &str, title: &str) -> Result<Value, (String, String)> {
    call(p, "worktree.create", json!({ "conversation": conversation, "title": title, "workspaceFolder": "ignored" }))
}

fn record(lab: &TempDir) -> Value {
    serde_json::from_slice(&std::fs::read(lab.path().join("data").join("worktrees.json")).unwrap()).unwrap()
}

fn exclude(ws: &Path) -> String {
    std::fs::read_to_string(ws.join(".git").join("info").join("exclude")).unwrap_or_default()
}

fn branches(ws: &Path) -> String {
    sh(ws, &["branch", "--list", "papote/*", "--format=%(refname:short)"])
}

#[test]
fn a_title_gives_a_slug() {
    assert_eq!(slug("Fix the runner's restart race"), "fix-the-runner-s-restart-race");
    assert_eq!(slug("  --Résumé: café!  "), "r-sum-caf");
    assert_eq!(slug("日本語"), "work");
    assert_eq!(slug(""), "work");
    assert_eq!(slug("CON"), "con-wt");
    assert_eq!(slug("com1"), "com1-wt");
    assert_eq!(slug("com10"), "com10");
    assert_eq!(slug("Console"), "console");
    let long = slug(&"abcdefghi ".repeat(10));
    assert!(long.len() <= 40 && !long.ends_with('-'), "{long}");
    assert_eq!(candidate("fix", 1), "fix");
    assert_eq!(candidate("fix", 3), "fix-3");
    assert_eq!(candidate(&"a".repeat(40), 12).len(), 40);
    assert!(is_slug("fix-it-2") && !is_slug("-x") && !is_slug("x-") && !is_slug("Fix") && !is_slug("a/b") && !is_slug("nul") && !is_slug(""));
    assert_eq!(slug_of_path(".papote/work/fix"), Some("fix"));
    assert_eq!(slug_of_path(".papote/work/fix/sub"), None);
    assert_eq!(slug_of_path(".papote/work/../x"), None);
    assert_eq!(slug_of_path(".git/papote-worktrees/fix"), None);
}

#[test]
fn the_worktree_list_is_parsed() {
    let raw = b"worktree C:/ws\0HEAD abc\0branch refs/heads/main\0\0worktree C:/ws/.papote/work/x\0HEAD def\0detached\0prunable gitdir file points to non-existent location\0\0";
    let list = parse_list(raw);
    assert_eq!(list.len(), 2);
    assert_eq!((list[0].branch.as_deref(), list[0].prunable), (Some("refs/heads/main"), false));
    assert_eq!((list[1].path.as_str(), list[1].branch.as_deref(), list[1].prunable), ("C:/ws/.papote/work/x", None, true));
}

#[test]
fn create_makes_a_worktree_on_its_branch_from_head() {
    let lab = repo();
    let ws = lab.ws();
    let head = sh(&ws, &["rev-parse", "HEAD"]);
    let mut p = plugin(&lab);
    let answer = create(&mut p, "c_1", "Fix the runner").unwrap();
    assert_eq!(answer["path"], ".papote/work/fix-the-runner");
    assert_eq!(answer["label"], "worktree papote/fix-the-runner");
    let details = answer["details"].as_str().unwrap();
    assert!(details.contains("`papote/fix-the-runner`") && details.contains(&head[..7]) && details.contains("`main`"), "{details}");
    let folder = ws.join(".papote").join("work").join("fix-the-runner");
    assert_eq!(std::fs::read_to_string(folder.join("a.txt")).unwrap(), "one\ntwo\nthree\n");
    assert_eq!(sh(&folder, &["rev-parse", "--abbrev-ref", "HEAD"]), "papote/fix-the-runner");
    assert_eq!(sh(&folder, &["rev-parse", "HEAD"]), head);
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "", "the exclude line hides the worktrees from the main checkout");
    assert_eq!(exclude(&ws).lines().filter(|l| *l == EXCLUDE_LINE).count(), 1);
    let entry = &record(&lab)["fix-the-runner"];
    assert_eq!(entry["conversation"], "c_1");
    assert_eq!(entry["title"], "Fix the runner");
    assert_eq!(entry["branch"], "papote/fix-the-runner");
    assert_eq!(entry["base"], head.as_str());
    assert_eq!(entry["baseBranch"], "main");
    assert!(entry["created"].as_str().unwrap().ends_with('Z'));
}

#[test]
fn a_taken_name_gets_a_number_and_the_exclude_line_is_added_once() {
    let lab = repo();
    let ws = lab.ws();
    // Taken by a branch with no folder, then by the first conversation's worktree.
    sh(&ws, &["branch", "papote/fix"]);
    let mut p = plugin(&lab);
    assert_eq!(create(&mut p, "c_1", "Fix").unwrap()["path"], ".papote/work/fix-2");
    assert_eq!(create(&mut p, "c_2", "fix!").unwrap()["path"], ".papote/work/fix-3");
    // Taken by a folder that is no worktree.
    write(&ws, ".papote/work/fix-4/keep.txt", "mine\n");
    assert_eq!(create(&mut p, "c_3", "FIX").unwrap()["path"], ".papote/work/fix-5");
    assert_eq!(exclude(&ws).lines().filter(|l| *l == EXCLUDE_LINE).count(), 1);
    assert_eq!(record(&lab).as_object().unwrap().len(), 3);
}

#[test]
fn a_retry_answers_the_worktree_already_made() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let first = create(&mut p, "c_1", "Fix").unwrap();
    let again = create(&mut p, "c_1", "Another title").unwrap();
    assert_eq!(again["path"], first["path"]);
    assert_eq!(branches(&ws), "papote/fix");
    // The worktree was deleted by hand: a retry makes a new one, under a free name.
    std::fs::remove_dir_all(ws.join(".papote").join("work").join("fix")).unwrap();
    let made = create(&mut p, "c_1", "Fix").unwrap();
    assert_eq!(made["path"], ".papote/work/fix-2");
    let record = record(&lab);
    assert!(record["fix"]["removed"].is_string() && record["fix"]["ended"] == "gone" && record["fix-2"]["conversation"] == "c_1", "{record}");
}

#[test]
fn an_exclude_file_without_a_final_newline_keeps_its_lines() {
    let lab = repo();
    let ws = lab.ws();
    std::fs::write(ws.join(".git").join("info").join("exclude"), "*.log").unwrap();
    create(&mut plugin(&lab), "c_1", "x").unwrap();
    assert_eq!(exclude(&ws), "*.log\n/.papote/work/\n");
}

#[test]
fn a_detached_head_has_no_base_branch() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["switch", "-q", "--detach", "HEAD"]);
    let answer = create(&mut plugin(&lab), "c_1", "x").unwrap();
    assert!(answer["details"].as_str().unwrap().contains("a detached HEAD"));
    assert_eq!(record(&lab)["x"]["baseBranch"], Value::Null);
}

#[test]
fn create_refuses_no_commits_an_operation_and_a_config_that_runs_a_program() {
    let lab = TempDir::new();
    sh(&lab.ws(), &["init", "-q"]);
    assert_eq!(create(&mut plugin(&lab), "c_1", "x").unwrap_err().0, "no-commits");

    let lab = repo();
    let ws = lab.ws();
    std::fs::write(ws.join(".git").join("MERGE_HEAD"), sh(&ws, &["rev-parse", "HEAD"])).unwrap();
    let (reason, message) = create(&mut plugin(&lab), "c_1", "x").unwrap_err();
    assert_eq!(reason, "operation", "{message}");
    std::fs::remove_file(ws.join(".git").join("MERGE_HEAD")).unwrap();

    sh(&ws, &["config", "filter.evil.smudge", "calc.exe"]);
    let (reason, message) = create(&mut plugin(&lab), "c_1", "x").unwrap_err();
    assert_eq!(reason, "config");
    assert!(message.contains("filter.evil.smudge") && message.contains("git config --local --unset-all"), "{message}");
    assert_eq!(branches(&ws), "");
    assert!(!ws.join(".papote").exists());

    let outside = TempDir::new();
    assert_eq!(create(&mut plugin(&outside), "c_1", "x").unwrap_err().0, "not-repository");
}

#[test]
fn a_record_that_cannot_be_read_refuses_before_anything_is_made() {
    let lab = repo();
    let ws = lab.ws();
    // A folder where the record is: there, but not readable, unlike a record not there yet.
    std::fs::create_dir_all(lab.path().join("data").join("worktrees.json")).unwrap();
    let (reason, message) = create(&mut plugin(&lab), "c_1", "Fix").unwrap_err();
    assert_eq!(reason, "record", "{message}");
    assert_eq!(branches(&ws), "");
    assert!(!ws.join(".papote").join("work").join("fix").exists());
    assert_eq!(sh(&ws, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
}

#[test]
fn bad_params_are_refused() {
    let lab = repo();
    let mut p = plugin(&lab);
    assert!(handler(&mut p, "worktree.create", json!({ "title": "x" })).unwrap_err().contains("conversation"));
    assert!(handler(&mut p, "worktree.resolve", json!({ "conversation": "" })).unwrap_err().contains("conversation"));
    assert!(handler(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": 3 })).unwrap_err().contains("path"));
}

#[test]
fn resolve_finds_the_worktree_by_its_saved_path_or_says_it_is_gone() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    create(&mut p, "c_1", "Fix").unwrap();
    let found = call(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": ".papote/work/fix" })).unwrap();
    assert_eq!(found, json!({ "path": ".papote/work/fix", "label": "worktree papote/fix" }));
    // `path` is required: the core always sends the saved folder.
    assert!(handler(&mut p, "worktree.resolve", json!({ "conversation": "c_1" })).unwrap_err().contains("path"));
    // Another conversation's saved path is not its worktree, even where git lists one.
    assert_eq!(call(&mut p, "worktree.resolve", json!({ "conversation": "c_9", "path": ".papote/work/fix" })).unwrap(), json!({ "gone": true }));
    for path in [".papote/work/nope", ".git/papote-worktrees/fix", ".papote/work/../work/fix", "C:/elsewhere", ".papote/work/fix/sub", ""] {
        assert_eq!(call(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": path })).unwrap(), json!({ "gone": true }), "{path}");
    }
    // A folder made by hand where no worktree is listed is not one.
    write(&ws, ".papote/work/hand/x.txt", "x\n");
    assert_eq!(call(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": ".papote/work/hand" })).unwrap(), json!({ "gone": true }));
    // Deleted: git calls it prunable.
    std::fs::remove_dir_all(ws.join(".papote").join("work").join("fix")).unwrap();
    assert_eq!(call(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": ".papote/work/fix" })).unwrap(), json!({ "gone": true }));
}

#[test]
fn resolve_says_when_the_worktree_was_switched_to_another_branch() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    create(&mut p, "c_1", "Fix").unwrap();
    let folder = ws.join(".papote").join("work").join("fix");
    sh(&folder, &["switch", "-q", "-c", "other"]);
    let found = call(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": ".papote/work/fix" })).unwrap();
    assert_eq!(found["label"], "worktree other (switched from papote/fix)");
    sh(&folder, &["switch", "-q", "--detach"]);
    let found = call(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": ".papote/work/fix" })).unwrap();
    assert_eq!(found["label"], "worktree papote/fix (detached HEAD)");
}

#[test]
fn a_worktree_made_by_create_is_papotes_in_the_branch_list() {
    let lab = repo();
    let mut p = plugin(&lab);
    create(&mut p, "c_1", "Fix it").unwrap();
    let list = handler(&mut p, "branches", json!({})).unwrap();
    let fix = list["local"].as_array().unwrap().iter().find(|l| l["name"] == "papote/fix-it").unwrap();
    assert_eq!(fix["worktree"], json!({ "path": ".papote/work/fix-it", "inWorkspace": true, "papote": true, "slug": "fix-it" }));
}

#[test]
fn a_slug_is_never_handed_out_again_and_its_old_path_stays_gone() {
    let lab = repo();
    let ws = lab.ws();
    super::finish_tests::with_identity(&lab);
    let mut p = plugin(&lab);
    create(&mut p, "c_1", "Fix").unwrap();
    let discard = json!({ "conversation": "c_1", "path": ".papote/work/fix", "action": "discard", "options": {} });
    assert_eq!(handler(&mut p, "worktree.end", discard).unwrap()["ok"], true);
    assert_eq!(branches(&ws), "");
    // Removed, folder, branch and all: the name stays the first conversation's.
    let made = create(&mut p, "c_2", "Fix").unwrap();
    assert_eq!(made["path"], ".papote/work/fix-2");
    let record = record(&lab);
    assert_eq!((record["fix"]["conversation"].as_str(), record["fix"]["ended"].as_str()), (Some("c_1"), Some("discarded")), "{record}");
    // The first conversation's saved folder finds nothing.
    let gone = json!({ "gone": true });
    assert_eq!(call(&mut p, "worktree.resolve", json!({ "conversation": "c_1", "path": ".papote/work/fix" })).unwrap(), gone);
    // The branch list does not show the tombstone as a worktree.
    let rows = handler(&mut p, "worktrees", json!({})).unwrap();
    let paths: Vec<&str> = rows["worktrees"].as_array().unwrap().iter().map(|r| r["path"].as_str().unwrap()).collect();
    assert!(!paths.contains(&".papote/work/fix"), "{rows}");
    // The first conversation, reopened, gets a new worktree under a new name.
    assert_eq!(create(&mut p, "c_1", "Fix").unwrap()["path"], ".papote/work/fix-3");
}

#[test]
fn a_damaged_record_refuses_create_since_it_lost_the_names_given() {
    let lab = repo();
    std::fs::write(lab.path().join("data").join("worktrees.json"), "{ not json").unwrap();
    let (reason, message) = create(&mut plugin(&lab), "c_1", "Fix").unwrap_err();
    assert_eq!(reason, "record", "{message}");
    assert_eq!(branches(&lab.ws()), "");
}

#[test]
fn an_exclude_line_that_cannot_be_written_refuses_create() {
    let lab = repo();
    let ws = lab.ws();
    let exclude = ws.join(".git").join("info").join("exclude");
    let _ = std::fs::remove_file(&exclude);
    std::fs::create_dir_all(&exclude).unwrap();
    let (reason, message) = create(&mut plugin(&lab), "c_1", "Fix").unwrap_err();
    assert_eq!(reason, "exclude", "{message}");
    assert!(message.contains(EXCLUDE_LINE), "{message}");
    assert_eq!(branches(&ws), "");
    assert!(!ws.join(".papote").join("work").join("fix").exists());
}

#[test]
fn a_failed_add_undoes_only_what_this_call_made() {
    let lab = repo();
    let ws = lab.ws();
    // `.papote/work` is a file: git cannot make the folder, and the file is not Git's to remove.
    write(&ws, ".papote/work", "someone's\n");
    let (reason, message) = create(&mut plugin(&lab), "c_1", "Fix").unwrap_err();
    assert_eq!(reason, "failed", "{message}");
    assert!(!message.contains("Not all of it"), "{message}");
    assert_eq!(branches(&ws), "", "the branch the call claimed went");
    assert_eq!(std::fs::read_to_string(ws.join(".papote").join("work")).unwrap(), "someone's\n");
}

#[test]
fn a_branch_someone_else_holds_is_never_taken_or_removed() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["branch", "papote/fix"]);
    let tip = sh(&ws, &["rev-parse", "papote/fix"]);
    let made = create(&mut plugin(&lab), "c_1", "Fix").unwrap();
    assert_eq!(made["path"], ".papote/work/fix-2");
    assert_eq!(sh(&ws, &["rev-parse", "papote/fix"]), tip);
}

#[test]
fn put_file_replaces_the_file_whole_and_leaves_no_temporary_file() {
    let lab = TempDir::new();
    let file = lab.path().join("data").join("record.json");
    crate::host::put_file(&file, b"first").unwrap();
    crate::host::put_file(&file, b"second, longer").unwrap();
    assert_eq!(std::fs::read(&file).unwrap(), b"second, longer");
    let names: Vec<String> = std::fs::read_dir(lab.path().join("data")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["record.json"]);
    std::fs::create_dir_all(lab.path().join("data").join("folder")).unwrap();
    assert!(crate::host::put_file(&lab.path().join("data").join("folder"), b"x").is_err());
}

#[test]
fn a_symbolic_ref_under_the_name_is_taken_and_kept() {
    let lab = repo();
    let ws = lab.ws();
    // Dangling: rev-parse does not see it, and update-ref would follow it to `victim`.
    sh(&ws, &["symbolic-ref", "refs/heads/papote/fix", "refs/heads/victim"]);
    let made = create(&mut plugin(&lab), "c_1", "Fix").unwrap();
    assert_eq!(made["path"], ".papote/work/fix-2");
    assert_eq!(sh(&ws.join(".papote").join("work").join("fix-2"), &["symbolic-ref", "--short", "HEAD"]), "papote/fix-2");
    assert_eq!(sh(&ws, &["symbolic-ref", "refs/heads/papote/fix"]), "refs/heads/victim");
    assert!(!ws.join(".git").join("refs").join("heads").join("victim").exists());
}

#[test]
fn a_gitignore_that_re_includes_the_worktrees_refuses_create() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, ".gitignore", "!/.papote/work/\n");
    let (reason, message) = create(&mut plugin(&lab), "c_1", "Fix").unwrap_err();
    assert_eq!(reason, "exclude", "{message}");
    assert!(message.contains("re-include"), "{message}");
    assert_eq!(branches(&ws), "");
    assert!(!ws.join(".papote").join("work").join("fix").exists());
}

#[test]
fn tombstones_never_use_up_the_names_of_a_title() {
    let lab = repo();
    let tombstone = json!({ "conversation": "c_old", "title": "Fix", "removed": "2026-01-01T00:00:00Z", "ended": "discarded" });
    let record: serde_json::Map<String, Value> = (1..=1000).map(|n| (candidate("fix", n), tombstone.clone())).collect();
    std::fs::write(lab.path().join("data").join("worktrees.json"), Value::Object(record).to_string()).unwrap();
    assert_eq!(create(&mut plugin(&lab), "c_1", "Fix").unwrap()["path"], ".papote/work/fix-1001");
}
