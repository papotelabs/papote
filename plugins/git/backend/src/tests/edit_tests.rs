//! `stage`, `unstage`, `commit` and `push`, as handlers and as the agent's tools, on real
//! temporary repositories, with a bare folder beside the workspace for a remote (wiki: Git
//! plugin › Slices, G2): the refusals, the notices, the settings, the token and never a force.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::branch_tests::{commit, sh_any};
use super::{NativeHost, Rig, TempDir, call, handler, plugin, repo, sh, write};
use crate::host::{Host, Run, RunError, RunOutput};
use crate::network::TOKEN_ENV;
use crate::plugin::GitPlugin;

fn refused<'a>(answer: &'a Value, reason: &str) -> &'a str {
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some(reason)), "{answer}");
    answer["message"].as_str().unwrap()
}

fn ok(answer: &Value) {
    assert_eq!(answer["ok"], true, "{answer}");
}

/// The files of the index that differ from HEAD, as `M a.txt` lines.
fn staged(ws: &Path) -> Vec<String> {
    sh(ws, &["diff", "--cached", "--name-status"]).lines().map(|l| l.replace('\t', " ")).collect()
}

fn untracked(ws: &Path) -> Vec<String> {
    sh(ws, &["ls-files", "--others", "--exclude-standard"]).lines().map(str::to_owned).collect()
}

/// A workspace with `origin`, a bare folder beside it, still empty.
fn with_bare() -> TempDir {
    let lab = repo();
    sh(lab.path(), &["init", "-q", "--bare", "bare.git"]);
    sh(&lab.ws(), &["remote", "add", "origin", "../bare.git"]);
    lab
}

fn settings(p: &mut Rig, values: &Value) {
    let message = json!({ "jsonrpc": "2.0", "method": "papote/settings.changed", "params": { "changed": [], "settings": values } });
    p.handle(&message.to_string());
}

fn changes_notices(p: &mut Rig) -> usize {
    p.outbox().messages().iter().filter(|m| m.contains("\"name\":\"changes\"")).count()
}

#[test]
fn stage_takes_the_paths_given_literally_and_all() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "a.txt", "changed\n");
    write(&ws, "b.txt", "bee\n");
    write(&ws, "x.txt", "ex\n");
    write(&ws, "[x].txt", "brackets\n");
    write(&ws, "-n.txt", "dash\n");
    let mut p = plugin(&lab);

    ok(&handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap());
    assert_eq!(staged(&ws), ["A b.txt"]);
    // A pattern is a name, not a pattern; a leading dash is not an option.
    let answer = handler(&mut p, "stage", json!({ "paths": ["[x].txt", "-n.txt"] })).unwrap();
    ok(&answer);
    assert_eq!(answer["count"], 2);
    assert_eq!(staged(&ws), ["A -n.txt", "A [x].txt", "A b.txt"]);
    assert_eq!(untracked(&ws), ["x.txt"]);

    let answer = handler(&mut p, "stage", json!({ "all": true })).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["all"].as_bool()), (Some(true), Some(true)));
    assert!(untracked(&ws).is_empty());
    assert!(staged(&ws).contains(&"M a.txt".to_owned()));
}

#[test]
fn stage_takes_a_deletion_and_refuses_a_path_that_is_not_there() {
    let lab = repo();
    let ws = lab.ws();
    std::fs::remove_file(ws.join("a.txt")).unwrap();
    let mut p = plugin(&lab);
    ok(&handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap());
    assert_eq!(staged(&ws), ["D a.txt"]);
    let answer = handler(&mut p, "stage", json!({ "paths": ["nope.txt"] })).unwrap();
    refused(&answer, "not-found");
}

#[test]
fn stage_and_unstage_need_paths_or_all_and_nothing_else() {
    let lab = repo();
    let mut p = plugin(&lab);
    for method in ["stage", "unstage"] {
        assert!(handler(&mut p, method, json!({})).unwrap_err().contains("paths"));
        assert!(handler(&mut p, method, json!({ "paths": [], "all": false })).is_err());
        assert!(handler(&mut p, method, json!({ "paths": ["a.txt"], "all": true })).unwrap_err().contains("not both"));
        assert!(handler(&mut p, method, json!({ "paths": ["../x"] })).unwrap_err().contains("leaves the repository"));
        assert!(handler(&mut p, method, json!({ "paths": [1] })).is_err());
        assert!(handler(&mut p, method, json!({ "paths": "a.txt" })).is_err());
        assert!(handler(&mut p, method, json!({ "paths": ["a.txt"], "force": true })).unwrap_err().contains("unknown argument"));
    }
}

#[test]
fn unstage_puts_files_back_and_keeps_their_content() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "a.txt", "changed\n");
    write(&ws, "b.txt", "bee\n");
    let mut p = plugin(&lab);
    handler(&mut p, "stage", json!({ "all": true })).unwrap();
    ok(&handler(&mut p, "unstage", json!({ "paths": ["a.txt"] })).unwrap());
    assert_eq!(staged(&ws), ["A b.txt"]);
    assert_eq!(std::fs::read_to_string(ws.join("a.txt")).unwrap(), "changed\n");
    let answer = handler(&mut p, "unstage", json!({ "all": true })).unwrap();
    assert_eq!(answer["all"], true);
    ok(&answer);
    assert!(staged(&ws).is_empty());
    assert_eq!(untracked(&ws), ["b.txt"]);
    assert_eq!(std::fs::read_to_string(ws.join("b.txt")).unwrap(), "bee\n");
}

#[test]
fn unstage_before_the_first_commit_removes_from_the_index_only() {
    let lab = TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q"]);
    write(&ws, "one.txt", "1\n");
    write(&ws, "two.txt", "2\n");
    write(&ws, "dir/three.txt", "3\n");
    let mut p = plugin(&lab);
    ok(&handler(&mut p, "stage", json!({ "all": true })).unwrap());
    assert_eq!(sh(&ws, &["ls-files"]), "dir/three.txt\none.txt\ntwo.txt");
    ok(&handler(&mut p, "unstage", json!({ "paths": ["one.txt", "dir"] })).unwrap());
    assert_eq!(sh(&ws, &["ls-files"]), "two.txt");
    ok(&handler(&mut p, "unstage", json!({ "all": true })).unwrap());
    assert_eq!(sh(&ws, &["ls-files"]), "");
    assert_eq!(std::fs::read_to_string(ws.join("one.txt")).unwrap(), "1\n");
    assert_eq!(std::fs::read_to_string(ws.join("dir/three.txt")).unwrap(), "3\n");
}

#[test]
fn a_write_that_worked_tells_the_views_and_a_refusal_does_not() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    let mut p = plugin(&lab);
    handler(&mut p, "stage", json!({ "paths": ["nope.txt"] })).unwrap();
    assert_eq!(changes_notices(&mut p), 0);
    handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(changes_notices(&mut p), 1);
    let first = p.outbox().messages().iter().rev().find(|m| m.contains("\"name\":\"changes\"")).unwrap().clone();
    assert!(first.contains("\"fingerprint\":\""), "{first}");
    // The same state told again is still told: a write always refreshes the pane.
    handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(changes_notices(&mut p), 2);
    // `changes` after it finds the fingerprint already known.
    handler(&mut p, "changes", json!({})).unwrap();
    assert_eq!(changes_notices(&mut p), 2);
}

#[test]
fn commit_makes_a_commit_with_the_settings_identity() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    sh(&ws, &["add", "b.txt"]);
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    let answer = handler(&mut p, "commit", json!({ "message": "Add bee\n\n# not a comment\nbody" })).unwrap();
    ok(&answer);
    assert_eq!((answer["branch"].as_str(), answer["summary"].as_str(), answer["amended"].as_bool()), (Some("main"), Some("Add bee"), Some(false)));
    assert_eq!(answer["commit"].as_str().unwrap(), sh(&ws, &["rev-parse", "--short=7", "HEAD"]));
    assert_eq!(sh(&ws, &["log", "-1", "--format=%an <%ae> | %cn"]), "Grace <grace@example.com> | Grace");
    assert_eq!(sh(&ws, &["log", "-1", "--format=%B"]), "Add bee\n\n# not a comment\nbody");
    assert_eq!(answer["list"]["head"], answer["commit"]);
    assert_eq!(changes_notices(&mut p), 1);
    assert!(staged(&ws).is_empty());
}

#[test]
fn commit_falls_back_to_the_repositorys_own_identity_and_says_what_is_missing() {
    let lab = repo();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    sh(&ws, &["add", "b.txt"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "commit", json!({ "message": "Bee" })).unwrap();
    let message = refused(&answer, "no-identity");
    assert!(message.contains("userName and userEmail"), "{message}");
    assert_eq!(answer["missing"], json!(["userName", "userEmail"]));
    settings(&mut p, &json!({ "userName": "Grace" }));
    let answer = handler(&mut p, "commit", json!({ "message": "Bee" })).unwrap();
    refused(&answer, "no-identity");
    assert_eq!(answer["missing"], json!(["userEmail"]));
    sh(&ws, &["config", "user.email", "local@example.com"]);
    ok(&handler(&mut p, "commit", json!({ "message": "Bee" })).unwrap());
    // The settings come first; the repository's config fills what they leave out.
    assert_eq!(sh(&ws, &["log", "-1", "--format=%an <%ae>"]), "Grace <local@example.com>");
    assert_eq!(sh(&ws, &["status", "--porcelain"]), "");
}

#[test]
fn commit_is_refused_for_an_empty_message_or_nothing_staged() {
    let lab = repo();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    write(&ws, "a.txt", "changed\n");
    let head = sh(&ws, &["rev-parse", "HEAD"]);
    refused(&handler(&mut p, "commit", json!({ "message": "  \n " })).unwrap(), "empty-message");
    // Unstaged changes are not a commit.
    refused(&handler(&mut p, "commit", json!({ "message": "Change" })).unwrap(), "nothing-staged");
    refused(&handler(&mut p, "commit", json!({ "message": "Bad\0message" })).unwrap(), "invalid-message");
    assert_eq!(sh(&ws, &["rev-parse", "HEAD"]), head);
    assert!(handler(&mut p, "commit", json!({})).is_err());
    assert!(handler(&mut p, "commit", json!({ "message": "x", "all": true })).unwrap_err().contains("unknown argument"));
    assert_eq!(changes_notices(&mut p), 0);
}

#[test]
fn commit_is_refused_during_an_operation_and_with_conflicts() {
    let lab = repo();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "other"]);
    commit(&ws, "a.txt", "main's\n", "Main");
    sh(&ws, &["switch", "-q", "other"]);
    commit(&ws, "a.txt", "other's\n", "Other");
    sh_any(&ws, &["merge", "main"]);
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    let answer = handler(&mut p, "commit", json!({ "message": "Merge" })).unwrap();
    refused(&answer, "operation");
    assert_eq!(answer["operation"]["kind"], "merge");
    // Staging goes on: it is how a conflict is resolved.
    write(&ws, "a.txt", "resolved\n");
    ok(&handler(&mut p, "stage", json!({ "paths": ["a.txt"] })).unwrap());
    sh(&ws, &["merge", "--abort"]);

    // A conflict without an operation: a stash applied over a change.
    sh(&ws, &["switch", "-q", "main"]);
    write(&ws, "a.txt", "stashed\n");
    sh(&ws, &["stash", "-q"]);
    commit(&ws, "a.txt", "newer\n", "Newer");
    sh_any(&ws, &["stash", "pop"]);
    let answer = handler(&mut p, "commit", json!({ "message": "Pop" })).unwrap();
    refused(&answer, "conflicts");
    assert_eq!(answer["files"], json!(["a.txt"]));
}

#[test]
fn commit_amends_the_last_commit_and_runs_no_hook_and_no_signing() {
    let lab = repo();
    let ws = lab.ws();
    let hook = "#!/bin/sh\necho ran >> hook-ran.txt\nexit 1\n";
    for name in ["pre-commit", "commit-msg", "post-commit"] {
        write(&ws, &format!(".git/hooks/{name}"), hook);
    }
    sh(&ws, &["config", "commit.gpgsign", "true"]);
    let before = sh(&ws, &["rev-list", "--count", "HEAD"]);
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    // Nothing staged: an amend may still change the message.
    let answer = handler(&mut p, "commit", json!({ "message": "First, reworded", "amend": true })).unwrap();
    ok(&answer);
    assert_eq!(answer["amended"], true);
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), before);
    assert_eq!(sh(&ws, &["log", "-1", "--format=%s"]), "First, reworded");
    assert!(!ws.join("hook-ran.txt").exists(), "a hook ran");

    write(&ws, "b.txt", "bee\n");
    ok(&handler(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap());
    ok(&handler(&mut p, "commit", json!({ "message": "Two" })).unwrap());
    assert_eq!(sh(&ws, &["rev-list", "--count", "HEAD"]), "2");
    assert!(!ws.join("hook-ran.txt").exists());
}

#[test]
fn commit_makes_the_first_commit_of_a_new_repository() {
    let lab = TempDir::new();
    let ws = lab.ws();
    sh(&ws, &["init", "-q"]);
    write(&ws, "one.txt", "1\n");
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));
    refused(&handler(&mut p, "commit", json!({ "message": "First" })).unwrap(), "nothing-staged");
    refused(&handler(&mut p, "commit", json!({ "message": "First", "amend": true })).unwrap(), "no-commits");
    handler(&mut p, "stage", json!({ "all": true })).unwrap();
    let answer = handler(&mut p, "commit", json!({ "message": "First" })).unwrap();
    ok(&answer);
    assert_eq!(sh(&ws, &["log", "--format=%s"]), "First");
    assert_eq!(answer["list"]["unborn"], false);
}

#[test]
fn push_without_an_upstream_asks_for_set_upstream_then_publishes_and_tracks() {
    let lab = with_bare();
    let ws = lab.ws();
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "push", json!({})).unwrap();
    let message = refused(&answer, "no-upstream");
    assert!(message.contains("setUpstream"), "{message}");
    assert_eq!((answer["branch"].as_str(), answer["remote"].as_str()), (Some("main"), Some("origin")));
    assert_eq!(changes_notices(&mut p), 0);

    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    ok(&answer);
    assert_eq!((answer["remote"].as_str(), answer["upstream"].as_str(), answer["newBranch"].as_bool()), (Some("origin"), Some("origin/main"), Some(true)));
    assert_eq!(sh(lab.path().join("bare.git").as_path(), &["rev-parse", "main"]), sh(&ws, &["rev-parse", "HEAD"]));
    assert_eq!(sh(&ws, &["config", "branch.main.remote"]), "origin");
    assert_eq!(answer["list"]["branch"], "main");
    assert_eq!(changes_notices(&mut p), 1);

    // Now it tracks: the next push goes with no argument, and a push of nothing says so.
    let again = handler(&mut p, "push", json!({})).unwrap();
    assert_eq!((again["ok"].as_bool(), again["upToDate"].as_bool()), (Some(true), Some(true)), "{again}");
    commit(&ws, "a.txt", "two\n", "Two");
    let answer = handler(&mut p, "push", json!({})).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["upToDate"].as_bool(), answer["newBranch"].as_bool()), (Some(true), Some(false), Some(false)), "{answer}");
    assert_eq!(sh(lab.path().join("bare.git").as_path(), &["rev-parse", "main"]), sh(&ws, &["rev-parse", "HEAD"]));
    assert_eq!(answer["list"]["ahead"], 0);
}

#[test]
fn push_goes_to_the_upstream_branch_under_its_own_name() {
    let lab = with_bare();
    let ws = lab.ws();
    sh(&ws, &["push", "-q", "origin", "main:trunk"]);
    sh(&ws, &["fetch", "-q", "origin"]);
    sh(&ws, &["branch", "-q", "--set-upstream-to=origin/trunk", "main"]);
    commit(&ws, "a.txt", "two\n", "Two");
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "push", json!({})).unwrap();
    ok(&answer);
    assert_eq!(answer["upstream"], "origin/trunk");
    assert_eq!(sh(lab.path().join("bare.git").as_path(), &["rev-parse", "trunk"]), sh(&ws, &["rev-parse", "HEAD"]));
}

#[test]
fn push_names_a_branch_and_a_remote_and_refuses_what_is_not_there() {
    let lab = with_bare();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "side"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "push", json!({ "branch": "side", "remote": "origin" })).unwrap();
    ok(&answer);
    assert_eq!(answer["branch"], "side");
    assert_eq!(sh(lab.path().join("bare.git").as_path(), &["branch", "--list", "side"]), "side");
    refused(&handler(&mut p, "push", json!({ "branch": "ghost" })).unwrap(), "not-found");
    refused(&handler(&mut p, "push", json!({ "branch": "--delete" })).unwrap(), "invalid-name");
    refused(&handler(&mut p, "push", json!({ "remote": "--receive-pack=x" })).unwrap(), "no-remote");
    assert!(handler(&mut p, "push", json!({ "force": true })).unwrap_err().contains("unknown argument"));
    sh(&ws, &["remote", "remove", "origin"]);
    refused(&handler(&mut p, "push", json!({ "setUpstream": true })).unwrap(), "no-remote");
    sh(&ws, &["switch", "-q", "--detach", "main"]);
    refused(&handler(&mut p, "push", json!({})).unwrap(), "detached");
}

#[test]
fn push_before_the_first_commit_is_refused() {
    let lab = TempDir::new();
    sh(&lab.ws(), &["init", "-q"]);
    let mut p = plugin(&lab);
    refused(&handler(&mut p, "push", json!({})).unwrap(), "no-commits");
}

#[test]
fn push_is_never_forced_whatever_the_config_says() {
    let lab = with_bare();
    let ws = lab.ws();
    sh(&ws, &["push", "-q", "-u", "origin", "main"]);
    // Someone else moves the remote's main.
    sh(lab.path(), &["clone", "-q", "bare.git", "other"]);
    let other = lab.path().join("other");
    commit(&other, "b.txt", "theirs\n", "Theirs");
    sh(&other, &["push", "-q", "origin", "main"]);
    let theirs = sh(&other, &["rev-parse", "HEAD"]);
    commit(&ws, "a.txt", "mine\n", "Mine");
    // A configured forcing refspec does not make the push a force.
    sh(&ws, &["config", "remote.origin.push", "+refs/heads/*:refs/heads/*"]);
    sh(&ws, &["config", "push.default", "matching"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "push", json!({})).unwrap();
    let message = refused(&answer, "rejected");
    assert!(message.contains("never forces"), "{message}");
    assert_eq!(answer["branch"], "main");
    assert_eq!(sh(lab.path().join("bare.git").as_path(), &["rev-parse", "main"]), theirs);
    assert_eq!(changes_notices(&mut p), 0);
    // The push of a single other name does not force either.
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    refused(&answer, "rejected");
}

#[test]
fn push_tells_a_remote_it_cannot_reach_from_one_that_asks_for_a_login() {
    let lab = with_bare();
    let ws = lab.ws();
    sh(&ws, &["remote", "set-url", "origin", "https://127.0.0.1:9/x.git"]);
    let mut p = plugin(&lab);
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    refused(&answer, "unreachable");
    sh(&ws, &["remote", "set-url", "origin", "ext::sh -c echo% pwned>pwned.txt"]);
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    assert_eq!(answer["ok"], false);
    assert!(!ws.join("pwned.txt").exists());
}

/// A host that refuses the Git token as the runner does when no secret is set, and keeps what
/// each `push` and `fetch` run carried.
struct NoToken {
    inner: NativeHost,
    runs: Rc<RefCell<Vec<(bool, bool)>>>,
}

impl Host for NoToken {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        let token = run.env.iter().any(|(k, v)| k == TOKEN_ENV && v == "secret:git/token");
        let helper = run.args.iter().any(|a| a.starts_with("credential.https://github.com.helper=!"));
        if run.args.iter().any(|a| a == "push" || a == "fetch") {
            self.runs.borrow_mut().push((token, helper));
        }
        if token {
            return Err(RunError::EnvRefused("secret:git/token is not set".to_owned()));
        }
        self.inner.git(run)
    }
    fn file_size(&self, path: &str) -> Option<u64> {
        self.inner.file_size(path)
    }
    fn exists(&self, path: &str) -> bool {
        self.inner.exists(path)
    }
    fn read(&self, path: &str) -> Option<Vec<u8>> {
        self.inner.read(path)
    }
    fn modified(&self, path: &str) -> Option<u64> {
        self.inner.modified(path)
    }
}

#[test]
fn an_https_remote_gets_the_token_by_reference_and_goes_without_when_none_is_set() {
    let lab = with_bare();
    let ws = lab.ws();
    sh(&ws, &["remote", "set-url", "origin", "https://127.0.0.1:9/x.git"]);
    let runs = Rc::new(RefCell::new(Vec::new()));
    let mut p = Server::new(GitPlugin::new(Box::new(NoToken { inner: NativeHost::new(&lab), runs: runs.clone() })));
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    refused(&answer, "unreachable");
    // First with the token's reference and the helper, refused by the runner, then without.
    assert_eq!(*runs.borrow(), [(true, true), (false, false)]);
    runs.borrow_mut().clear();
    let answer = handler(&mut p, "fetch", json!({})).unwrap();
    refused(&answer, "unreachable");
    assert_eq!(*runs.borrow(), [(true, true), (false, false)]);

    // A local remote is never offered the token.
    sh(&ws, &["remote", "set-url", "origin", "../bare.git"]);
    runs.borrow_mut().clear();
    ok(&handler(&mut p, "push", json!({ "setUpstream": true })).unwrap());
    assert_eq!(*runs.borrow(), [(false, false)]);
}

#[test]
fn the_token_is_given_to_github_only_and_never_written_in_an_argument() {
    let helper = crate::network::TOKEN_REF;
    assert_eq!(helper, "secret:git/token");
    let lab = with_bare();
    sh(&lab.ws(), &["remote", "set-url", "origin", "https://127.0.0.1:9/x.git"]);
    let seen = Rc::new(RefCell::new(Vec::<Vec<String>>::new()));
    struct Spy(NativeHost, Rc<RefCell<Vec<Vec<String>>>>);
    impl Host for Spy {
        fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
            self.1.borrow_mut().push(run.args.to_vec());
            self.0.git(run)
        }
        fn file_size(&self, path: &str) -> Option<u64> {
            self.0.file_size(path)
        }
        fn exists(&self, path: &str) -> bool {
            self.0.exists(path)
        }
        fn read(&self, path: &str) -> Option<Vec<u8>> {
            self.0.read(path)
        }
        fn modified(&self, path: &str) -> Option<u64> {
            self.0.modified(path)
        }
    }
    let mut p = Server::new(GitPlugin::new(Box::new(Spy(NativeHost::new(&lab), seen.clone()))));
    handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    let seen = seen.borrow();
    let pushes: Vec<&Vec<String>> = seen.iter().filter(|a| a.iter().any(|x| x == "push")).collect();
    assert_eq!(pushes.len(), 1);
    let args = pushes[0];
    // The helper is the plugin's own, on github.com's key alone; the helper list is reset first and
    // the askpass program stays empty; no force.
    let at = |needle: &str| args.iter().position(|a| a == needle).unwrap_or(usize::MAX);
    assert!(at("credential.helper=") < args.iter().position(|a| a.starts_with("credential.https://github.com.helper=")).unwrap());
    assert!(args.contains(&"core.askPass=".to_owned()));
    assert!(args.iter().all(|a| !a.contains("secret:") && !a.starts_with('+')), "{args:?}");
    assert!(args.iter().any(|a| a == "refs/heads/main:refs/heads/main"));
}

#[test]
fn the_agents_tools_do_the_same_and_say_a_refusal_as_an_error() {
    let lab = with_bare();
    let ws = lab.ws();
    write(&ws, "b.txt", "bee\n");
    let mut p = plugin(&lab);
    settings(&mut p, &json!({ "userName": "Grace", "userEmail": "grace@example.com" }));

    let answer = call(&mut p, "stage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(answer["ok"], true);
    assert_eq!(staged(&ws), ["A b.txt"]);
    assert_eq!(changes_notices(&mut p), 1);
    let error = call(&mut p, "stage", json!({ "paths": ["nope.txt"] })).unwrap_err();
    assert!(error.starts_with("not-found:"), "{error}");
    let answer = call(&mut p, "unstage", json!({ "paths": ["b.txt"] })).unwrap();
    assert_eq!(answer["ok"], true);
    assert!(staged(&ws).is_empty());
    call(&mut p, "stage", json!({ "all": true })).unwrap();

    assert!(call(&mut p, "commit", json!({ "message": " " })).unwrap_err().starts_with("empty-message:"));
    assert!(call(&mut p, "commit", json!({})).unwrap_err().contains("message"));
    let answer = call(&mut p, "commit", json!({ "message": "Bee" })).unwrap();
    assert_eq!(answer["summary"], "Bee");
    assert!(call(&mut p, "commit", json!({ "message": "Again" })).unwrap_err().starts_with("nothing-staged:"));

    assert!(call(&mut p, "push", json!({})).unwrap_err().starts_with("no-upstream:"));
    let answer = call(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    assert_eq!(answer["upstream"], "origin/main");
    assert_eq!(sh(lab.path().join("bare.git").as_path(), &["rev-parse", "main"]), sh(&ws, &["rev-parse", "HEAD"]));
    assert!(call(&mut p, "push", json!({ "force": true })).unwrap_err().contains("unknown argument force"));
    assert!(call(&mut p, "stage", json!({ "paths": "b.txt" })).unwrap_err().contains("array"));
}

#[test]
fn the_manifest_lists_the_tools_confirms_the_writes_and_declares_the_token_and_settings() {
    let manifest: Value = serde_json::from_str(include_str!("../../../plugin.json")).unwrap();
    let listed: Vec<&str> = manifest["tools"].as_array().unwrap().iter().map(|t| t.as_str().unwrap()).collect();
    assert_eq!(listed, crate::tools::NAMES);
    let described: Vec<String> = crate::tools::tools().as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_owned()).collect();
    assert_eq!(described, crate::tools::NAMES);
    let confirm = manifest["confirm"].as_object().unwrap();
    let mut confirmed: Vec<&str> = confirm.keys().map(String::as_str).collect();
    confirmed.sort_unstable();
    assert_eq!(confirmed, ["commit", "push", "stage", "unstage"]);
    assert_eq!(confirm["push"], "outside-workspace");
    for tool in ["stage", "unstage", "commit"] {
        assert_eq!(confirm[tool], "changes-workspace", "{tool}");
    }
    let secrets = manifest["permissions"]["secrets"].as_array().unwrap();
    assert_eq!(secrets.len(), 1);
    assert_eq!(secrets[0]["id"], "token");
    assert_eq!(manifest["settings"]["token"]["type"], "secret");
    for key in ["userName", "userEmail"] {
        assert_eq!(manifest["settings"][key]["type"], "string", "{key}");
    }
    assert_eq!(crate::handlers::NAMES.len(), 19);
}
