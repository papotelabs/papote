//! The tools through the protocol on real temporary repositories: log, show, blame, and the
//! conversation's working folder from `_meta`.

use serde_json::{Value, json};

use super::{call, call_meta, plugin, repo, sh, write};

/// Adds commits to `a.txt`'s repository: a renamed file, and one made by an agent with the trailer.
fn history() -> super::TempDir {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "old.md", "alpha\nneedle here\n");
    sh(&ws, &["add", "old.md"]);
    sh(&ws, &["commit", "-q", "-m", "Add old.md"]);
    sh(&ws, &["mv", "old.md", "docs.md"]);
    sh(&ws, &["commit", "-q", "-m", "Rename old.md"]);
    write(&ws, "a.txt", "one\ntwo by agent\nthree\n");
    sh(&ws, &["commit", "-q", "-am", "Agent change\n\nWhy it changed.\n\nPapote-Conversation: conv-42"]);
    lab
}

fn subjects(log: &Value) -> Vec<String> {
    log["commits"].as_array().unwrap().iter().map(|c| c["subject"].as_str().unwrap().to_owned()).collect()
}

#[test]
fn log_lists_commits_newest_first_with_their_conversation() {
    let lab = history();
    let log = call(&mut plugin(&lab), "log", json!({})).unwrap();
    assert_eq!(subjects(&log), ["Agent change", "Rename old.md", "Add old.md", "First"]);
    assert_eq!(log["commits"][0]["conversation"], "conv-42");
    assert_eq!(log["commits"][1]["conversation"], Value::Null);
    assert_eq!(log["commits"][0]["author"], "Ada");
    assert_eq!(log["commits"][0]["date"], "2026-11-20T10:00:00+01:00");
    assert_eq!(log["more"], false);
}

#[test]
fn log_of_a_file_follows_its_renames() {
    let lab = history();
    let log = call(&mut plugin(&lab), "log", json!({ "path": "docs.md" })).unwrap();
    assert_eq!(subjects(&log), ["Rename old.md", "Add old.md"]);
}

#[test]
fn log_limit_is_bounded_by_commits_listed() {
    let lab = history();
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "commitsListed": 2 }));
    let log = call(&mut p, "log", json!({ "limit": 10 })).unwrap();
    assert_eq!(subjects(&log).len(), 2);
    assert_eq!(log["more"], true);
    assert!(log["hint"].is_string());
    let one = call(&mut p, "log", json!({ "limit": 1, "rev": "HEAD~1" })).unwrap();
    assert_eq!(subjects(&one), ["Rename old.md"]);
}

#[test]
fn log_search_finds_the_commits_that_add_or_remove_a_text() {
    let lab = history();
    let log = call(&mut plugin(&lab), "log", json!({ "search": "needle" })).unwrap();
    assert_eq!(subjects(&log), ["Add old.md"]);
}

#[test]
fn show_gives_message_files_patch_and_conversation() {
    let lab = history();
    let mut p = plugin(&lab);
    let show = call(&mut p, "show", json!({})).unwrap();
    assert!(show["message"].as_str().unwrap().starts_with("Agent change\n\nWhy it changed."));
    assert_eq!(show["conversation"], "conv-42");
    assert_eq!(show["files"], json!([{ "path": "a.txt", "added": 1, "removed": 1, "binary": false }]));
    assert!(show["patch"].as_str().unwrap().contains("+two by agent"));
    assert_eq!(show["truncated"], false);
    let renamed = call(&mut p, "show", json!({ "rev": "HEAD~1" })).unwrap();
    assert_eq!(renamed["files"][0]["from"], "old.md");
    assert!(call(&mut p, "show", json!({ "rev": "no-such-branch" })).unwrap_err().starts_with("git show failed"));
}

#[test]
fn blame_rows_name_the_commit_and_its_conversation() {
    let lab = history();
    let mut p = plugin(&lab);
    let blame = call(&mut p, "blame", json!({ "path": "a.txt" })).unwrap();
    let rows = blame["rows"].as_array().unwrap();
    let spans: Vec<(u64, u64, Value)> = rows.iter().map(|r| (r["start"].as_u64().unwrap(), r["end"].as_u64().unwrap(), r["conversation"].clone())).collect();
    assert_eq!(spans, [(1, 1, Value::Null), (2, 2, json!("conv-42")), (3, 3, Value::Null)]);
    assert_eq!(rows[1]["summary"], "Agent change");
    assert_eq!(rows[0]["summary"], "First");
    let range = call(&mut p, "blame", json!({ "path": "a.txt", "start": 2, "end": 3 })).unwrap();
    assert_eq!(range["rows"].as_array().unwrap().len(), 2);
    let old = call(&mut p, "blame", json!({ "path": "a.txt", "rev": "HEAD~1" })).unwrap();
    assert_eq!(old["rows"].as_array().unwrap().len(), 1, "the whole file from First");
}

#[test]
fn blame_marks_uncommitted_lines_and_refuses_large_files() {
    let lab = history();
    write(&lab.ws(), "a.txt", "one\ntwo by agent\nthree\nfour\n");
    let mut p = plugin(&lab);
    let blame = call(&mut p, "blame", json!({ "path": "a.txt" })).unwrap();
    let last = blame["rows"].as_array().unwrap().last().unwrap().clone();
    assert_eq!((last["start"].clone(), last["uncommitted"].clone()), (json!(4), json!(true)));
    assert!(blame["note"].as_str().unwrap().contains("no conversation"));
    assert!(call(&mut p, "blame", json!({ "path": "a.txt", "start": 3, "end": 2 })).unwrap_err().contains("before start"));
    assert!(call(&mut p, "blame", json!({ "path": "missing.txt" })).unwrap_err().contains("is not a file"));
    write(&lab.ws(), "big.txt", &"x".repeat(3000));
    p.plugin.limits.apply(&json!({ "maxBlameKB": 2 }));
    assert!(call(&mut p, "blame", json!({ "path": "big.txt" })).unwrap_err().contains("too large to blame"));
}

#[test]
fn the_conversations_working_folder_is_read_when_it_is_inside_the_workspace() {
    let lab = history();
    let ws = lab.ws();
    sh(&ws, &["worktree", "add", "-q", "-b", "papote/fix", ".papote/work/fix", "HEAD"]);
    let worktree = ws.join(".papote").join("work").join("fix");
    write(&worktree, "wt.txt", "only here\n");
    let mut p = plugin(&lab);
    let meta = json!({ "papote/workingFolder": worktree.display().to_string() });
    let s = call_meta(&mut p, "status", json!({}), meta).unwrap();
    assert_eq!(s["branch"], "papote/fix");
    assert_eq!(s["changes"][0]["path"], "wt.txt");
    let outside = json!({ "papote/workingFolder": lab.path().join("data").display().to_string() });
    let refused = call_meta(&mut p, "status", json!({}), outside).unwrap_err();
    assert!(refused.contains("cannot be placed inside the workspace"), "a folder outside the workspace is refused, never the main checkout: {refused}");
}

#[test]
fn blame_reads_a_sha256_repository_and_its_uncommitted_lines() {
    let lab = super::TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q", "--object-format=sha256"]);
    write(&ws, "a.txt", "one\ntwo\n");
    sh(&ws, &["add", "a.txt"]);
    sh(&ws, &["commit", "-q", "-m", "First\n\nPapote-Conversation: conv-7"]);
    write(&ws, "a.txt", "one\nTWO\n");
    let blame = call(&mut plugin(&lab), "blame", json!({ "path": "a.txt" })).unwrap();
    let rows = blame["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 2, "{blame}");
    assert_eq!((rows[0]["hash"].as_str().map(str::len), rows[0]["conversation"].as_str()), (Some(64), Some("conv-7")));
    assert_eq!(rows[1]["uncommitted"], true);
}

#[test]
fn status_keeps_branches_an_array_and_says_when_it_is_cut() {
    let lab = repo();
    sh(&lab.ws(), &["branch", "-q", "b"]);
    sh(&lab.ws(), &["branch", "-q", "c"]);
    let mut p = plugin(&lab);
    let s = call(&mut p, "status", json!({})).unwrap();
    assert_eq!((s["branches"].as_array().map(Vec::len), s["branchesTotal"].as_u64(), s["branchesTruncated"].as_bool()), (Some(3), Some(3), Some(false)));
    p.plugin.limits.apply(&json!({ "commitsListed": 1 }));
    let s = call(&mut p, "status", json!({})).unwrap();
    assert_eq!((s["branches"].as_array().map(Vec::len), s["branchesTotal"].as_u64(), s["branchesTruncated"].as_bool()), (Some(1), Some(3), Some(true)));
}
