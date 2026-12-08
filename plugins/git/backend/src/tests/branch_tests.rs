//! The branch switcher's list and Fetch through the protocol, on real temporary repositories
//! with a remote that is a folder beside the workspace (wiki: Git plugin › The tab and the
//! panes, decision 11; slice G1b).

use std::path::Path;
use std::process::Command;

use serde_json::{Value, json};

use super::{TempDir, handler, plugin, repo, sh, write};
use crate::branches::{iso_utc, parse_track};
use crate::fetch::classify;

/// A workspace whose `main` tracks `origin/main` of the folder `up` beside it, which also has
/// `feature`; the workspace has fetched both.
pub fn with_remote() -> TempDir {
    let lab = repo();
    sh(lab.path(), &["clone", "-q", "ws", "up"]);
    let up = lab.path().join("up");
    sh(&up, &["switch", "-q", "-c", "feature"]);
    write(&up, "f.txt", "feature\n");
    sh(&up, &["add", "f.txt"]);
    sh(&up, &["commit", "-q", "-m", "Feature"]);
    sh(&up, &["switch", "-q", "main"]);
    let ws = lab.ws();
    sh(&ws, &["remote", "add", "origin", "../up"]);
    sh(&ws, &["fetch", "-q", "origin"]);
    sh(&ws, &["branch", "-q", "--set-upstream-to=origin/main", "main"]);
    lab
}

/// Commits a change of `file` in `dir`.
pub fn commit(dir: &Path, file: &str, text: &str, subject: &str) {
    write(dir, file, text);
    sh(dir, &["add", file]);
    sh(dir, &["commit", "-q", "-m", subject]);
}

/// Runs git in `dir` without asserting it worked (a merge left in conflict).
pub fn sh_any(dir: &Path, args: &[&str]) {
    let home = dir.ancestors().find(|p| p.join("home").is_dir()).unwrap().join("home");
    Command::new("git")
        .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
        .args(args)
        .current_dir(dir)
        .env("HOME", &home)
        .env("USERPROFILE", &home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .output()
        .unwrap();
}

fn names(rows: &Value, key: &str) -> Vec<String> {
    rows.as_array().unwrap().iter().map(|r| r[key].as_str().unwrap().to_owned()).collect()
}

#[test]
fn the_track_field_gives_ahead_behind_and_gone() {
    assert_eq!(parse_track("ahead 2, behind 3", true), (Some(2), Some(3), false));
    assert_eq!(parse_track("behind 1", true), (Some(0), Some(1), false));
    assert_eq!(parse_track("", true), (Some(0), Some(0), false));
    assert_eq!(parse_track("gone", true), (None, None, true));
    assert_eq!(parse_track("", false), (None, None, false));
}

#[test]
fn milliseconds_become_an_iso_utc_time() {
    assert_eq!(iso_utc(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso_utc(1_795_780_800_000), "2026-11-27T12:00:00Z");
    assert_eq!(iso_utc(951_782_400_000), "2000-02-29T00:00:00Z");
}

#[test]
fn fetch_failures_are_told_apart() {
    let reason = |text: &str| classify(text).0;
    assert_eq!(reason("git fetch failed: fatal: could not read Username for 'https://github.com': terminal prompts disabled"), "credentials");
    assert_eq!(reason("fatal: Authentication failed for 'https://example.com/x.git/'"), "credentials");
    assert_eq!(reason("fatal: unable to access 'https://gitlab.com/x/': Received HTTP code 403 from proxy after CONNECT"), "host-not-granted");
    assert_eq!(reason("Host key verification failed.\nfatal: Could not read from remote repository."), "ssh");
    assert_eq!(reason("fatal: unable to access 'https://nowhere.invalid/': Could not resolve host: nowhere.invalid"), "unreachable");
    assert_eq!(reason("fatal: '../gone' does not appear to be a git repository"), "failed");
}

#[test]
fn branches_lists_head_locals_remote_only_branches_and_remotes() {
    let lab = with_remote();
    let ws = lab.ws();
    commit(&ws, "a.txt", "local\n", "Local");
    commit(&lab.path().join("up"), "b.txt", "up\n", "Upstream");
    sh(&ws, &["fetch", "-q", "origin"]);
    sh(&ws, &["branch", "-q", "old"]);
    write(&ws, "a.txt", "dirty\n");
    let mut p = plugin(&lab);
    let list = handler(&mut p, "branches", json!({})).unwrap();
    assert_eq!(list["state"], "ok");
    assert_eq!(list["branch"], "main");
    assert_eq!(list["detached"], false);
    assert_eq!(list["head"].as_str().unwrap().len(), 7);
    assert_eq!(list["upstream"], "origin/main");
    assert_eq!((list["ahead"].as_u64(), list["behind"].as_u64()), (Some(1), Some(1)));
    assert_eq!(list["dirty"], true);
    assert_eq!(list["operation"], Value::Null);
    let main = list["local"].as_array().unwrap().iter().find(|l| l["name"] == "main").unwrap();
    assert_eq!(
        (main["current"].as_bool(), main["upstream"].as_str(), main["ahead"].as_u64(), main["behind"].as_u64()),
        (Some(true), Some("origin/main"), Some(1), Some(1))
    );
    assert_eq!(main["worktree"], Value::Null, "checked out here, not elsewhere");
    let old = list["local"].as_array().unwrap().iter().find(|l| l["name"] == "old").unwrap();
    assert_eq!((old["upstream"].clone(), old["ahead"].clone()), (Value::Null, Value::Null));
    assert_eq!(list["localTotal"], 2);
    assert_eq!(names(&list["remote"], "ref"), ["origin/feature"], "origin/main has its local branch");
    assert_eq!(list["remote"][0]["remote"], "origin");
    assert_eq!(list["remote"][0]["name"], "feature");
    assert!(list["remote"][0]["date"].as_str().unwrap().starts_with("2026-11-20T"));
    assert_eq!(list["remotes"][0]["name"], "origin");
    assert_eq!(list["remotes"][0]["url"], "../up");
    assert!(list["remotes"][0]["lastFetch"].as_str().unwrap().ends_with('Z'), "{}", list["remotes"]);
}

#[test]
fn branches_names_the_worktree_that_has_a_branch() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["worktree", "add", "-q", "-b", "papote/fix-it", ".git/papote-worktrees/fix-it"]);
    let mut p = plugin(&lab);
    let list = handler(&mut p, "branches", json!({})).unwrap();
    let fix = list["local"].as_array().unwrap().iter().find(|l| l["name"] == "papote/fix-it").unwrap();
    assert_eq!(fix["worktree"], json!({ "path": ".git/papote-worktrees/fix-it", "inWorkspace": true, "papote": true, "slug": "fix-it" }));
}

#[test]
fn branches_says_a_detached_head_an_operation_and_the_limit() {
    let lab = repo();
    let ws = lab.ws();
    commit(&ws, "a.txt", "two\n", "Second");
    commit(&ws, "a.txt", "three\n", "Third");
    sh(&ws, &["switch", "-q", "-c", "side", "HEAD~2"]);
    commit(&ws, "a.txt", "side\n", "Side");
    sh_any(&ws, &["rebase", "main"]);
    let mut p = plugin(&lab);
    let list = handler(&mut p, "branches", json!({})).unwrap();
    assert_eq!(list["detached"], true);
    assert_eq!(list["branch"], Value::Null);
    assert_eq!(list["operation"], json!({ "kind": "rebase", "step": 1, "total": 1, "branch": "side", "onto": "main" }));
    sh(&ws, &["rebase", "--abort"]);
    sh(&ws, &["switch", "-q", "--detach", "main"]);
    let message =
        json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": ["branchesListed"], "settings": { "branchesListed": 1 } } });
    p.handle(&message.to_string());
    let list = handler(&mut p, "branches", json!({})).unwrap();
    assert_eq!((list["detached"].as_bool(), list["operation"].clone()), (Some(true), Value::Null));
    assert_eq!(list["local"].as_array().unwrap().len(), 1);
    assert_eq!(list["localTotal"], 2);
}

#[test]
fn a_rebase_names_its_branch_and_the_onto_branch_when_one_points_at_it() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["switch", "-q", "-c", "fix/ci-cache"]);
    commit(&ws, "a.txt", "fix\n", "Fix");
    sh(&ws, &["switch", "-q", "main"]);
    commit(&ws, "a.txt", "main\n", "Main");
    sh(&ws, &["switch", "-q", "fix/ci-cache"]);
    sh_any(&ws, &["rebase", "main"]);
    let mut p = plugin(&lab);
    let list = handler(&mut p, "branches", json!({})).unwrap();
    assert_eq!(list["detached"], true);
    assert_eq!(list["operation"]["branch"], "fix/ci-cache");
    assert_eq!(list["operation"]["onto"], "main");
    // The onto commit no longer has a branch: the branch is still known, the onto is not.
    sh(&ws, &["branch", "-q", "-m", "main", "trunk"]);
    sh(&ws, &["branch", "-q", "-f", "trunk", "fix/ci-cache"]);
    let list = handler(&mut p, "branches", json!({})).unwrap();
    assert_eq!(list["operation"]["branch"], "fix/ci-cache");
    assert_eq!(list["operation"]["onto"], Value::Null);
}

#[test]
fn branches_in_a_folder_that_is_not_a_repository_says_so() {
    let lab = TempDir::new();
    let mut p = plugin(&lab);
    let list = handler(&mut p, "branches", json!({})).unwrap();
    assert_eq!(list["state"], "not-repository");
    let answer = handler(&mut p, "branch.create", json!({ "name": "x" })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some("not-repository")));
}

#[test]
fn a_remote_folder_with_spaces_keeps_its_whole_url_and_its_last_fetch() {
    let lab = repo();
    sh(lab.path(), &["clone", "-q", "--bare", "ws", "up dir.git"]);
    let ws = lab.ws();
    sh(&ws, &["remote", "add", "origin", "../up dir.git"]);
    sh(&ws, &["remote", "add", "other", "../elsewhere.git"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "fetch", json!({ "remote": "origin" })).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    let remotes = &answer["list"]["remotes"];
    assert_eq!(remotes[0]["url"], "../up dir.git", "{remotes}");
    assert!(remotes[0]["lastFetch"].is_string(), "{remotes}");
    let status = super::call(&mut p, "status", json!({})).unwrap();
    assert_eq!(status["remotes"][0]["url"], "../up dir.git");
}

#[test]
fn fetch_says_new_moved_branches_and_behind_counts() {
    let lab = with_remote();
    let up = lab.path().join("up");
    commit(&up, "b.txt", "up\n", "Upstream");
    sh(&up, &["branch", "-q", "fresh"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "fetch", json!({})).unwrap();
    assert_eq!(answer["ok"], true, "{answer}");
    assert_eq!(answer["remote"], "origin");
    assert_eq!(answer["new"], json!(["fresh"]));
    assert_eq!(answer["updated"], json!(["main"]));
    assert_eq!(answer["behind"], json!([{ "branch": "main", "behind": 1, "was": 0 }]));
    assert_eq!(answer["list"]["behind"], 1);
    assert!(answer["list"]["remotes"][0]["lastFetch"].is_string());
    let again = handler(&mut p, "fetch", json!({ "remote": "origin" })).unwrap();
    assert_eq!((again["new"].clone(), again["updated"].clone(), again["behind"].clone()), (json!([]), json!([]), json!([])));
}

#[test]
fn fetch_refuses_an_unknown_remote_and_says_why_one_failed() {
    let lab = with_remote();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "fetch", json!({ "remote": "--upload-pack=x" })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some("no-remote")));
    sh(&ws, &["remote", "set-url", "origin", "../nowhere"]);
    let answer = handler(&mut p, "fetch", json!({})).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some("failed")));
    assert!(answer["message"].as_str().unwrap().contains("nowhere"));
    sh(&ws, &["remote", "remove", "origin"]);
    let answer = handler(&mut p, "fetch", json!({})).unwrap();
    assert_eq!(answer["reason"], "no-remote");
    assert!(handler(&mut p, "fetch", json!({ "remotes": "x" })).unwrap_err().contains("unknown argument"));
}

#[test]
fn fetch_never_waits_for_a_credential() {
    let lab = repo();
    let ws = lab.ws();
    // A port nothing listens on: git fails at once, without asking anything.
    sh(&ws, &["remote", "add", "origin", "https://127.0.0.1:9/x.git"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "fetch", json!({})).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some("unreachable")), "{answer}");
}
