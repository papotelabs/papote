//! `push`, as a handler and as the agent's tool, and the remotes a push or a fetch may reach
//! (`edit.rs`, `network.rs`). A push goes only to https URLs, so these tests stand a bare folder
//! beside the workspace in for `https://github.com/ada/x.git` with the [`Github`] host: the plugin
//! sees and checks only the https URL; the host redirects git's own push and fetch runs to the
//! folder. A push to a local folder is refused, its hooks never run, and the token is given only
//! when every URL is on github.com.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use serde_json::{Value, json};

use papote_plugin_sdk::Server;

use super::branch_tests::commit;
use super::{NativeHost, Rig, TempDir, call, handler, repo, sh, write};
use crate::host::{Host, Run, RunError, RunOutput};
use crate::network::{TOKEN_ENV, TOKEN_REF};
use crate::plugin::GitPlugin;

/// The https URL the tests' remote has.
const GITHUB: &str = "https://github.com/ada/x.git";

fn refused<'a>(answer: &'a Value, reason: &str) -> &'a str {
    assert_eq!((answer["ok"].as_bool(), answer["reason"].as_str()), (Some(false), Some(reason)), "{answer}");
    answer["message"].as_str().unwrap()
}

fn ok(answer: &Value) {
    assert_eq!(answer["ok"], true, "{answer}");
}

fn changes_notices(p: &mut Rig) -> usize {
    p.outbox().messages().iter().filter(|m| m.contains("\"name\":\"changes\"")).count()
}

/// One push or fetch run: its arguments and whether it carried the token's reference.
#[derive(Debug, Clone)]
pub(super) struct Seen {
    pub(super) args: Vec<String>,
    pub(super) token: bool,
}

pub(super) type Runs = Rc<RefCell<Vec<Seen>>>;

/// A host that runs git natively and keeps each push, fetch and ls-remote run. With `redirect`, those runs
/// get, right before their command, `-c url.<bare>.insteadOf=<GITHUB>` and, unless `strict`,
/// `-c protocol.file.allow=always`: they come after the plugin's own options and win, so github.com
/// is the bare folder. With `refuse_token`, a run that carries the token is refused as the runner
/// refuses it when no secret is set. `extra` options go with the redirect's (another
/// `insteadOf`, so that a second push URL reaches a folder of its own).
pub(super) struct Github {
    inner: NativeHost,
    redirect: Option<String>,
    strict: bool,
    refuse_token: bool,
    runs: Runs,
    pub(super) extra: Vec<String>,
}

impl Host for Github {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        let refs: Vec<&str> = run.args.iter().map(String::as_str).collect();
        let at = refs.iter().position(|a| matches!(*a, "push" | "fetch" | "ls-remote"));
        let Some(at) = at else { return self.inner.git(run) };
        let token = run.env.iter().any(|(k, v)| k == TOKEN_ENV && v == TOKEN_REF);
        self.runs.borrow_mut().push(Seen { args: run.args.to_vec(), token });
        if token && self.refuse_token {
            return Err(RunError::EnvRefused("secret:git/token is not set".to_owned()));
        }
        let mut args = run.args.to_vec();
        if let Some(bare) = &self.redirect {
            let mut extra = vec!["-c".to_owned(), format!("url.{bare}.insteadOf={GITHUB}")];
            if !self.strict {
                extra.extend(["-c".to_owned(), "protocol.file.allow=always".to_owned()]);
            }
            extra.extend(self.extra.iter().cloned());
            args.splice(at..at, extra);
        }
        self.inner.git(&Run { args: &args, cwd: run.cwd, env: run.env, stdin: run.stdin, timeout_ms: run.timeout_ms })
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
    fn write(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.write(path, bytes)
    }
    fn put(&self, path: &str, bytes: &[u8]) -> Result<(), String> {
        self.inner.put(path, bytes)
    }
    fn remove_tree(&self, path: &str) -> Result<(), crate::sweep::Stuck> {
        self.inner.remove_tree(path)
    }
    fn links(&self, path: &str) -> Result<Vec<String>, crate::sweep::Stuck> {
        self.inner.links(path)
    }
    fn remove_links(&self, path: &str, names: &[String]) -> Result<(), crate::sweep::Stuck> {
        self.inner.remove_links(path, names)
    }
    fn event(&mut self, event: &papote_plugin_sdk::events::Event) {
        self.inner.event(event);
    }
}

/// A workspace whose `origin` is [`GITHUB`], with an empty bare folder beside it standing in.
pub(super) fn with_github() -> TempDir {
    let lab = repo();
    sh(lab.path(), &["init", "-q", "--bare", "bare.git"]);
    sh(&lab.ws(), &["remote", "add", "origin", GITHUB]);
    lab
}

pub(super) fn bare(lab: &TempDir) -> std::path::PathBuf {
    lab.path().join("bare.git")
}

/// The host that takes [`GITHUB`] to the lab's bare folder, and the runs it keeps.
pub(super) fn redirected(lab: &TempDir, refuse_token: bool, strict: bool) -> (Github, Runs) {
    let runs = Runs::default();
    let path = bare(lab).display().to_string().replace('\\', "/");
    let inner = NativeHost::new(lab);
    (Github { inner, redirect: Some(path), strict, refuse_token, runs: runs.clone(), extra: Vec::new() }, runs)
}

fn host(lab: &TempDir, refuse_token: bool, strict: bool) -> (Rig, Runs) {
    let (host, runs) = redirected(lab, refuse_token, strict);
    (Server::new(GitPlugin::new(Box::new(host))), runs)
}

pub(super) fn github(lab: &TempDir) -> Rig {
    host(lab, false, false).0
}

#[test]
fn push_without_an_upstream_asks_for_set_upstream_then_publishes_and_tracks() {
    let lab = with_github();
    let ws = lab.ws();
    let mut p = github(&lab);
    let answer = handler(&mut p, "push", json!({})).unwrap();
    let message = refused(&answer, "no-upstream");
    assert!(message.contains("setUpstream"), "{message}");
    assert_eq!((answer["branch"].as_str(), answer["remote"].as_str()), (Some("main"), Some("origin")));
    assert_eq!(changes_notices(&mut p), 0);

    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    ok(&answer);
    assert_eq!((answer["remote"].as_str(), answer["upstream"].as_str(), answer["newBranch"].as_bool()), (Some("origin"), Some("origin/main"), Some(true)));
    assert_eq!(sh(&bare(&lab), &["rev-parse", "main"]), sh(&ws, &["rev-parse", "HEAD"]));
    assert_eq!(sh(&ws, &["config", "branch.main.remote"]), "origin");
    assert_eq!(answer["list"]["branch"], "main");
    assert_eq!(changes_notices(&mut p), 1);

    // Now it tracks: the next push goes with no argument, and a push of nothing says so.
    let again = handler(&mut p, "push", json!({})).unwrap();
    assert_eq!((again["ok"].as_bool(), again["upToDate"].as_bool()), (Some(true), Some(true)), "{again}");
    commit(&ws, "a.txt", "two\n", "Two");
    let answer = handler(&mut p, "push", json!({})).unwrap();
    assert_eq!((answer["ok"].as_bool(), answer["upToDate"].as_bool(), answer["newBranch"].as_bool()), (Some(true), Some(false), Some(false)), "{answer}");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "main"]), sh(&ws, &["rev-parse", "HEAD"]));
}

#[test]
fn push_goes_to_the_upstream_branch_under_its_own_name() {
    let lab = with_github();
    let ws = lab.ws();
    sh(&ws, &["push", "-q", bare(&lab).to_str().unwrap(), "main:trunk"]);
    sh(&ws, &["update-ref", "refs/remotes/origin/trunk", "main"]);
    sh(&ws, &["branch", "-q", "--set-upstream-to=origin/trunk", "main"]);
    commit(&ws, "a.txt", "two\n", "Two");
    let mut p = github(&lab);
    let answer = handler(&mut p, "push", json!({})).unwrap();
    ok(&answer);
    assert_eq!(answer["upstream"], "origin/trunk");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "trunk"]), sh(&ws, &["rev-parse", "HEAD"]));
}

#[test]
fn push_names_a_branch_and_a_remote_and_refuses_what_is_not_there() {
    let lab = with_github();
    let ws = lab.ws();
    sh(&ws, &["branch", "-q", "side"]);
    let mut p = github(&lab);
    let answer = handler(&mut p, "push", json!({ "branch": "side", "remote": "origin" })).unwrap();
    ok(&answer);
    assert_eq!(answer["branch"], "side");
    assert_eq!(sh(&bare(&lab), &["branch", "--list", "side"]), "side");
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
    let mut p = github(&lab);
    refused(&handler(&mut p, "push", json!({})).unwrap(), "no-commits");
}

#[test]
fn push_is_never_forced_whatever_the_config_says() {
    let lab = with_github();
    let ws = lab.ws();
    let mut p = github(&lab);
    ok(&handler(&mut p, "push", json!({ "setUpstream": true })).unwrap());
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
    let notices = changes_notices(&mut p);
    let answer = handler(&mut p, "push", json!({})).unwrap();
    let message = refused(&answer, "rejected");
    assert!(message.contains("never forces"), "{message}");
    assert_eq!(answer["branch"], "main");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "main"]), theirs);
    assert_eq!(changes_notices(&mut p), notices);
}

#[test]
fn push_tells_a_remote_it_cannot_reach() {
    let lab = with_github();
    let ws = lab.ws();
    sh(&ws, &["remote", "set-url", "origin", "https://127.0.0.1:9/x.git"]);
    let mut p = super::plugin(&lab);
    refused(&handler(&mut p, "push", json!({ "setUpstream": true })).unwrap(), "unreachable");
    sh(&ws, &["remote", "set-url", "origin", "ext::sh -c echo% pwned>pwned.txt"]);
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    assert_eq!(answer["ok"], false);
    assert!(!ws.join("pwned.txt").exists());
}

/// Gives the bare folder `name` beside the workspace a `pre-receive` hook that writes the token's
/// variable to `hook-ran.txt` in the lab, as the review's reproduction did; answers that file.
fn hook(lab: &TempDir, name: &str) -> PathBuf {
    let marker = lab.path().join("hook-ran.txt");
    let shown = marker.display().to_string().replace('\\', "/");
    let script = format!("{name}/hooks/pre-receive");
    write(lab.path(), &script, &format!("#!/bin/sh\necho \"token=${TOKEN_ENV}\" > '{shown}'\n"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(lab.path().join(&script), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    marker
}

/// A new bare folder `name` beside the workspace, with the hook of [`hook`].
fn hooked(lab: &TempDir, name: &str) -> PathBuf {
    sh(lab.path(), &["init", "-q", "--bare", name]);
    hook(lab, name)
}

#[test]
fn a_push_to_a_local_folder_is_refused_and_its_hooks_never_run() {
    let lab = repo();
    let ran = hooked(&lab, "target.git");
    let ws = lab.ws();
    sh(&ws, &["remote", "add", "origin", "../target.git"]);
    let runs = Runs::default();
    let host = Github { inner: NativeHost::new(&lab), redirect: None, strict: false, refuse_token: false, runs: runs.clone(), extra: Vec::new() };
    let mut p = Server::new(GitPlugin::new(Box::new(host)));
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    let message = refused(&answer, "not-https");
    assert!(message.contains("../target.git") && message.contains("hooks"), "{message}");
    assert!(call(&mut p, "push", json!({ "setUpstream": true })).unwrap_err().starts_with("not-https:"));
    // A file:// URL is a local folder too.
    let url = format!("file:///{}", lab.path().join("target.git").display().to_string().replace('\\', "/").trim_start_matches('/'));
    sh(&ws, &["remote", "set-url", "origin", &url]);
    refused(&handler(&mut p, "push", json!({ "setUpstream": true })).unwrap(), "not-https");
    assert!(runs.borrow().is_empty(), "no push ran: {:?}", runs.borrow());
    assert!(!ran.exists(), "the target's hook ran");
}

#[test]
fn every_push_url_is_checked_and_one_local_among_https_ones_refuses_the_push() {
    let lab = repo();
    let ran = hooked(&lab, "target.git");
    let ws = lab.ws();
    sh(&ws, &["remote", "add", "origin", GITHUB]);
    sh(&ws, &["config", "--add", "remote.origin.pushurl", GITHUB]);
    sh(&ws, &["config", "--add", "remote.origin.pushurl", "../target.git"]);
    let (mut p, runs) = host(&lab, false, false);
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    let message = refused(&answer, "not-https");
    assert!(message.contains("../target.git"), "{message}");
    assert!(runs.borrow().is_empty(), "no push ran, with the token or without: {:?}", runs.borrow());
    assert!(!ran.exists(), "the target's hook ran");
}

#[test]
fn a_push_never_reaches_a_local_folder_even_when_its_https_url_leads_to_one() {
    // The URL checked is https, but git is made to resolve it to a folder (as a config changed
    // between the check and the push would): the push's own protocol.file.allow=never stops it.
    let lab = with_github();
    let ran = hook(&lab, "bare.git");
    let (mut p, runs) = host(&lab, false, true);
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    assert_eq!(answer["ok"], false, "{answer}");
    assert!(answer["message"].as_str().unwrap().contains("transport 'file' not allowed"), "{answer}");
    assert!(!ran.exists(), "the target's hook ran");
    for seen in runs.borrow().iter() {
        let always = seen.args.iter().position(|a| a == "protocol.file.allow=always").unwrap();
        let never = seen.args.iter().rposition(|a| a == "protocol.file.allow=never").unwrap();
        assert!(never > always, "{:?}", seen.args);
    }
}

#[test]
fn the_token_goes_only_where_every_url_is_github_and_the_run_goes_without_when_none_is_set() {
    let lab = with_github();
    let (mut p, runs) = host(&lab, true, false);
    ok(&handler(&mut p, "push", json!({ "setUpstream": true })).unwrap());
    // First with the token's reference and the helper, refused by the runner, then without.
    let tokens: Vec<bool> = runs.borrow().iter().map(|s| s.token).collect();
    assert_eq!(tokens, [true, false]);
    let helper = |s: &Seen| s.args.iter().any(|a| a.starts_with("credential.https://github.com.helper=!"));
    assert!(helper(&runs.borrow()[0]) && !helper(&runs.borrow()[1]));
    runs.borrow_mut().clear();
    ok(&handler(&mut p, "fetch", json!({})).unwrap());
    let tokens: Vec<bool> = runs.borrow().iter().map(|s| s.token).collect();
    assert_eq!(tokens, [true, false]);

    // Another https host, or a local folder to fetch from, never gets the token.
    let ws = lab.ws();
    for url in ["https://127.0.0.1:9/x.git", "https://github.com.example/x.git", "../bare.git"] {
        sh(&ws, &["remote", "set-url", "origin", url]);
        runs.borrow_mut().clear();
        handler(&mut p, "fetch", json!({})).unwrap();
        assert!(runs.borrow().iter().all(|s| !s.token), "{url}: {:?}", runs.borrow());
    }
    // A second fetch URL that is not github's takes the token away too.
    sh(&ws, &["remote", "set-url", "origin", GITHUB]);
    sh(&ws, &["config", "--add", "remote.origin.url", "../bare.git"]);
    runs.borrow_mut().clear();
    handler(&mut p, "fetch", json!({})).unwrap();
    assert!(runs.borrow().iter().all(|s| !s.token), "{:?}", runs.borrow());
}

#[test]
fn the_token_is_given_by_reference_and_never_written_in_an_argument() {
    let lab = with_github();
    let (mut p, runs) = host(&lab, false, false);
    ok(&handler(&mut p, "push", json!({ "setUpstream": true })).unwrap());
    let runs = runs.borrow();
    assert_eq!(runs.len(), 1);
    let args = &runs[0].args;
    assert!(runs[0].token);
    // The helper is the plugin's own, on github.com's key alone; the helper list is reset first and
    // the askpass program stays empty; no force, no submodule.
    let at = |needle: &str| args.iter().position(|a| a == needle).unwrap_or(usize::MAX);
    assert!(at("credential.helper=") < args.iter().position(|a| a.starts_with("credential.https://github.com.helper=")).unwrap());
    assert!(args.contains(&"core.askPass=".to_owned()));
    assert!(args.contains(&"--recurse-submodules=no".to_owned()));
    assert!(args.iter().all(|a| !a.contains("secret:") && !a.starts_with('+')), "{args:?}");
    assert!(args.iter().any(|a| a == "refs/heads/main:refs/heads/main"));
}

#[test]
fn a_push_stopped_for_time_says_it_may_have_reached_the_remote() {
    let lab = with_github();
    struct Slow(NativeHost);
    impl Host for Slow {
        fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
            if run.args.iter().any(|a| a == "push") {
                return Ok(RunOutput { exit_code: None, timed_out: true, stdout: Vec::new(), stderr: Vec::new(), dropped: 0 });
            }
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
    let mut p = Server::new(GitPlugin::new(Box::new(Slow(NativeHost::new(&lab)))));
    let answer = handler(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    let message = refused(&answer, "timeout");
    assert!(message.contains("may have reached origin") && message.contains("Fetch to check"), "{message}");
    assert_eq!(answer["branch"], "main");
    let error = call(&mut p, "push", json!({ "setUpstream": true })).unwrap_err();
    assert!(error.starts_with("timeout:") && error.contains("Fetch to check"), "{error}");
}

#[test]
fn the_agents_push_tool_does_the_same_and_says_a_refusal_as_an_error() {
    let lab = with_github();
    let ws = lab.ws();
    let mut p = github(&lab);
    assert!(call(&mut p, "push", json!({})).unwrap_err().starts_with("no-upstream:"));
    let answer = call(&mut p, "push", json!({ "setUpstream": true })).unwrap();
    assert_eq!(answer["upstream"], "origin/main");
    assert_eq!(sh(&bare(&lab), &["rev-parse", "main"]), sh(&ws, &["rev-parse", "HEAD"]));
    assert!(call(&mut p, "push", json!({ "force": true })).unwrap_err().contains("unknown argument \"force\""));
}
