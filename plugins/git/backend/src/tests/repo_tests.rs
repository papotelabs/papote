//! The tools through the protocol on real temporary repositories: status, diff and the edge
//! states of reading (wiki: Git plugin › Edge states).

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::{NativeHost, TempDir, call, plugin, repo, sh, write};
use crate::host::RunError;
use crate::plugin::GitPlugin;

fn paths(changes: &Value) -> Vec<String> {
    changes
        .as_array()
        .unwrap()
        .iter()
        .map(|c| format!("{}{} {}", c["staged"].as_str().unwrap(), c["unstaged"].as_str().unwrap(), c["path"].as_str().unwrap()))
        .collect()
}

#[test]
fn tools_list_has_eleven_closed_object_schemas() {
    let lab = TempDir::new();
    let mut p = plugin(&lab);
    let answer: Value = serde_json::from_str(&p.handle(r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#).unwrap()).unwrap();
    let tools = answer["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["status", "diff", "log", "show", "blame", "stage", "unstage", "commit", "push", "create_pull_request", "show_changes"]);
    for tool in tools {
        assert_eq!(tool["inputSchema"]["type"], "object");
        assert_eq!(tool["inputSchema"]["additionalProperties"], false);
    }
}

#[test]
fn a_folder_that_is_not_a_repository_says_so() {
    let lab = TempDir::new();
    let error = call(&mut plugin(&lab), "status", json!({})).unwrap_err();
    assert!(error.contains("is not a Git repository"), "{error}");
}

#[test]
fn git_missing_says_to_install_it() {
    let lab = repo();
    let mut host = NativeHost::new(&lab);
    host.refuse = Some(RunError::ProgramMissing("git".into()));
    let error = call(&mut Server::new(GitPlugin::new(Box::new(host))), "status", json!({})).unwrap_err();
    assert!(error.starts_with("git was not found: install it, then use Detect again"), "{error}");
}

#[test]
fn unknown_arguments_and_tools_are_refused_before_git_runs() {
    let lab = TempDir::new();
    let mut p = plugin(&lab);
    assert_eq!(call(&mut p, "status", json!({ "path": "x" })).unwrap_err(), "unknown argument \"path\": git.status takes none");
    assert!(call(&mut p, "pull", json!({})).unwrap_err().contains("no tool pull"));
    assert_eq!(call(&mut p, "push", json!({ "force": true })).unwrap_err(), "unknown argument \"force\": git.push takes remote, branch, setUpstream");
    assert!(call(&mut p, "log", json!({ "rev": "--output=/tmp/x" })).is_err());
}

#[test]
fn status_lists_changes_branches_remotes_and_recent_commits() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "a.txt", "one\nTWO\nthree\n");
    write(&ws, "b.txt", "new\n");
    sh(&ws, &["add", "b.txt"]);
    write(&ws, "notes/todo.md", "x\n");
    sh(&ws, &["branch", "feature"]);
    sh(&ws, &["remote", "add", "origin", "https://ada:s3cret@github.com/ada/repo.git"]);
    let s = call(&mut plugin(&lab), "status", json!({})).unwrap();
    assert_eq!(s["branch"], "main");
    assert_eq!(s["detached"], false);
    assert_eq!(s["unborn"], false);
    assert_eq!(s["operation"], Value::Null);
    assert_eq!(paths(&s["changes"]), [".M a.txt", "A. b.txt", "?? notes/"]);
    assert_eq!(s["changesTotal"], 3);
    assert_eq!(s["truncated"], false);
    let branches: Vec<&str> = s["branches"].as_array().unwrap().iter().map(|b| b["name"].as_str().unwrap()).collect();
    assert_eq!(branches, ["feature", "main"]);
    assert_eq!(s["remotes"], json!([{ "name": "origin", "url": "https://github.com/ada/repo.git" }]));
    assert!(!s.to_string().contains("s3cret"));
    assert_eq!(s["commits"][0]["subject"], "First");
}

#[test]
fn status_is_capped_by_max_status_files() {
    let lab = repo();
    for n in 0..4 {
        write(&lab.ws(), &format!("u{n}.txt"), "x\n");
    }
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "maxStatusFiles": 2 }));
    let s = call(&mut p, "status", json!({})).unwrap();
    assert_eq!(s["changes"].as_array().unwrap().len(), 2);
    assert_eq!(s["changesTotal"], 4);
    assert_eq!(s["truncated"], true);
    assert!(s["hint"].as_str().unwrap().contains("maxStatusFiles"));
}

#[test]
fn no_commit_yet_is_unborn_and_its_staged_files_diff_against_nothing() {
    let lab = TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q"]);
    write(&ws, "a.txt", "hello\n");
    sh(&ws, &["add", "a.txt"]);
    let mut p = plugin(&lab);
    let s = call(&mut p, "status", json!({})).unwrap();
    assert_eq!((s["unborn"].clone(), s["branch"].clone(), s["head"].clone()), (json!(true), json!("main"), Value::Null));
    assert_eq!(s["commits"], json!([]));
    let log = call(&mut p, "log", json!({})).unwrap();
    assert_eq!(log["commits"], json!([]));
    assert!(log["note"].as_str().unwrap().contains("no commits yet"));
    let d = call(&mut p, "diff", json!({ "path": "a.txt" })).unwrap();
    assert!(d["patch"].as_str().unwrap().contains("+hello"), "{d}");
    let staged = call(&mut p, "diff", json!({ "against": "staged" })).unwrap();
    assert_eq!(staged["files"][0]["path"], "a.txt");
    assert!(call(&mut p, "show", json!({})).unwrap_err().contains("no commits yet"));
}

#[test]
fn detached_head_has_no_branch() {
    let lab = repo();
    let ws = lab.ws();
    let head = sh(&ws, &["rev-parse", "HEAD"]);
    sh(&ws, &["checkout", "-q", "--detach", &head]);
    let s = call(&mut plugin(&lab), "status", json!({})).unwrap();
    assert_eq!(s["branch"], Value::Null);
    assert_eq!(s["detached"], true);
    assert_eq!(s["head"], json!(&head[..7]));
}

#[test]
fn a_workspace_inside_a_repository_is_refused() {
    let lab = TempDir::new();
    let top = lab.path().join("top");
    std::fs::create_dir_all(&top).unwrap();
    sh(&top, &["init", "-q"]);
    // The lab's workspace folder is moved under the repository's top.
    let inner = top.join("pkg");
    std::fs::create_dir_all(&inner).unwrap();
    let mut host = NativeHost::new(&lab);
    host.set_workspace(inner);
    let error = call(&mut Server::new(GitPlugin::new(Box::new(host))), "status", json!({})).unwrap_err();
    assert!(error.contains("the repository's top is outside this workspace's folder"), "{error}");
}

#[test]
fn a_git_file_pointing_outside_the_workspace_is_refused() {
    let lab = TempDir::new();
    let real = lab.path().join("real");
    std::fs::create_dir_all(&real).unwrap();
    sh(&real, &["init", "-q"]);
    let ws = lab.ws();
    std::fs::write(ws.join(".git"), format!("gitdir: {}\n", real.join(".git").display().to_string().replace('\\', "/"))).unwrap();
    let error = call(&mut plugin(&lab), "status", json!({})).unwrap_err();
    assert!(error.contains("is outside this workspace's folder"), "{error}");
}

#[test]
fn a_merge_in_progress_is_the_operation() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["checkout", "-q", "-b", "other"]);
    write(&ws, "a.txt", "one\nOTHER\nthree\n");
    sh(&ws, &["commit", "-q", "-am", "Other"]);
    sh(&ws, &["checkout", "-q", "main"]);
    write(&ws, "a.txt", "one\nMAIN\nthree\n");
    sh(&ws, &["commit", "-q", "-am", "Main"]);
    let merge = std::process::Command::new("git").args(["-c", "user.name=A", "-c", "user.email=a@b", "merge", "other"]).current_dir(&ws).output().unwrap();
    assert!(!merge.status.success());
    let s = call(&mut plugin(&lab), "status", json!({})).unwrap();
    assert_eq!(s["operation"], "merge");
    assert_eq!(s["conflicts"], json!([{ "path": "a.txt", "code": "UU" }]));
}

#[test]
fn diff_of_a_file_the_whole_change_and_the_staged_change() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "a.txt", "one\nTWO\nthree\n");
    write(&ws, "b.txt", "bee\n");
    sh(&ws, &["add", "b.txt"]);
    write(&ws, "new.txt", "fresh\n");
    let mut p = plugin(&lab);
    let one = call(&mut p, "diff", json!({ "path": "a.txt" })).unwrap();
    assert_eq!((one["added"].clone(), one["removed"].clone()), (json!(1), json!(1)));
    assert!(one["patch"].as_str().unwrap().contains("-two\n+TWO"));
    assert_eq!((one["binary"].clone(), one["truncated"].clone(), one["whitespaceOnly"].clone()), (json!(false), json!(false), json!(false)));
    let whole = call(&mut p, "diff", json!({})).unwrap();
    let files: Vec<&str> = whole["files"].as_array().unwrap().iter().map(|f| f["path"].as_str().unwrap()).collect();
    assert_eq!(files, ["a.txt", "b.txt"]);
    assert_eq!(whole["untracked"], json!(["new.txt"]));
    let staged = call(&mut p, "diff", json!({ "against": "staged" })).unwrap();
    assert_eq!(staged["files"].as_array().unwrap().len(), 1);
    let fresh = call(&mut p, "diff", json!({ "path": "new.txt" })).unwrap();
    assert_eq!(fresh["untracked"], true);
    assert!(fresh["patch"].as_str().unwrap().contains("+fresh"), "{fresh}");
    let none = call(&mut p, "diff", json!({ "path": "a.txt", "against": "staged" })).unwrap();
    assert!(none["note"].as_str().unwrap().contains("no change"));
    assert!(call(&mut p, "diff", json!({ "against": "base" })).unwrap_err().contains("worktrees are not in this version"));
}

#[test]
fn diff_says_whitespace_only_and_ignores_it_on_request() {
    let lab = repo();
    write(&lab.ws(), "a.txt", "one  \ntwo\nthree\n");
    let mut p = plugin(&lab);
    let d = call(&mut p, "diff", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(d["whitespaceOnly"], true);
    let ignored = call(&mut p, "diff", json!({ "path": "a.txt", "whitespace": "ignore-all" })).unwrap();
    assert_eq!(ignored["patch"], "");
    assert_eq!(ignored["whitespace"], "ignore-all");
}

#[test]
fn diff_of_a_binary_file_has_no_patch() {
    let lab = repo();
    let ws = lab.ws();
    std::fs::write(ws.join("logo.png"), [0x89u8, b'P', b'N', b'G', 0, 0, 1, 2]).unwrap();
    sh(&ws, &["add", "logo.png"]);
    let d = call(&mut plugin(&lab), "diff", json!({ "path": "logo.png" })).unwrap();
    assert_eq!(d["binary"], true);
    assert_eq!(d["patch"], "");
}

#[test]
fn diff_is_cut_at_max_agent_diff_kb_and_files_only_above_max_diff_kb() {
    let lab = repo();
    let big: String = (0..400).map(|n| format!("line {n} of a long change\n")).collect();
    write(&lab.ws(), "a.txt", &big);
    let mut p = plugin(&lab);
    p.plugin.limits.apply(&json!({ "maxAgentDiffKB": 1 }));
    let cut = call(&mut p, "diff", json!({ "path": "a.txt" })).unwrap();
    assert_eq!(cut["truncated"], true);
    assert!(cut["patch"].as_str().unwrap().len() <= 1024);
    assert!(cut["hint"].as_str().unwrap().contains("maxAgentDiffKB"));
    p.plugin.limits.apply(&json!({ "maxDiffKB": 2 }));
    let listed = call(&mut p, "diff", json!({})).unwrap();
    assert_eq!(listed["patch"], "");
    assert_eq!(listed["truncated"], true);
    assert_eq!(listed["files"][0]["path"], "a.txt");
    assert!(listed["hint"].as_str().unwrap().contains("maxDiffKB"));
}
