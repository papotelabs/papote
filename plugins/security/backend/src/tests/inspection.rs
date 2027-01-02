//! The built-in checks on a slow computer: a git command that outlasts what is left of the timer's
//! tick ends with the plugin's own time limit, never with the runner's 15 s (which restarts the
//! component). The checks go on at the next tick, are given up plainly when a command runs out of
//! time twice, and nothing partial or empty is ever presented as their result. The host here says a
//! command ran out of time, as the runner would; nothing sleeps.

use std::cell::RefCell;
use std::rc::Rc;

use papote_plugin_sdk::Server;
use serde_json::{Value, json};

use super::{Lab, NativeHost, Spawned, call, commit_all, handler, kinds, native, plugin_with, repo, scan_state, tick, write};
use crate::host::{Ended, Host, Run, RunError, RunOutput, Spawn};
use crate::plugin::SecurityPlugin;

/// What the slow host was asked, and how many more times its slow command runs out of time.
pub(super) struct Slow {
    pub(super) left: usize,
    /// Which command is slow.
    slow: fn(&[String]) -> bool,
    /// Every git command's arguments and the time it was given.
    asked: Vec<(Vec<String>, u32)>,
}

pub(super) type Shared = Rc<RefCell<Slow>>;

/// The test host, but the slow command runs out of time while `left` lasts.
struct SlowHost {
    inner: NativeHost,
    slow: Shared,
}

/// Whether `args` is the `git grep` of the committed files.
pub(super) fn grep_head(args: &[String]) -> bool {
    args.iter().any(|arg| arg == "grep") && args.last().is_some_and(|arg| arg == "HEAD")
}

pub(super) fn ran(args: &[String], command: &str) -> bool {
    args.iter().any(|arg| arg == command)
}

impl Host for SlowHost {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        let mut slow = self.slow.borrow_mut();
        slow.asked.push((run.args.to_vec(), run.timeout_ms));
        if (slow.slow)(run.args) && slow.left > 0 {
            slow.left -= 1;
            return Ok(RunOutput { exit_code: None, timed_out: true, stdout: Vec::new(), stderr: Vec::new(), dropped: 0 });
        }
        drop(slow);
        self.inner.git(run)
    }
    fn root(&self) -> std::path::PathBuf {
        self.inner.root()
    }
    fn data(&self) -> std::path::PathBuf {
        self.inner.data()
    }
    fn run(&mut self, spawn: &Spawn) -> Result<Ended, RunError> {
        self.inner.run(spawn)
    }
    fn spawn(&mut self, spawn: &Spawn) -> Result<u64, RunError> {
        self.inner.spawn(spawn)
    }
    fn poll(&mut self, handle: u64) -> Option<Ended> {
        self.inner.poll(handle)
    }
    fn kill(&mut self, handle: u64) {
        self.inner.kill(handle);
    }
    fn container(&mut self, args: Value) -> Result<Value, String> {
        self.inner.container(args)
    }
}

/// A plugin whose committed-files grep runs out of time `times` times; and what its host was asked.
pub(super) fn slow_plugin(lab: &Lab, times: usize) -> (Server<SecurityPlugin>, Shared) {
    slow_plugin_on(lab, times, grep_head)
}

pub(super) fn slow_plugin_on(lab: &Lab, times: usize, slow: fn(&[String]) -> bool) -> (Server<SecurityPlugin>, Shared) {
    let (plugin, slow, _) = slow_plugin_with(lab, times, slow, Value::Null, &[]);
    (plugin, slow)
}

/// As [`slow_plugin_on`], with `settings` and faked scanner programs; also answers the programs started.
pub(super) fn slow_plugin_with(
    lab: &Lab,
    times: usize,
    slow: fn(&[String]) -> bool,
    settings: Value,
    fakes: &[(&str, Option<Ended>)],
) -> (Server<SecurityPlugin>, Shared, Spawned) {
    let slow = Rc::new(RefCell::new(Slow { left: times, slow, asked: Vec::new() }));
    let host = SlowHost { inner: native(lab, fakes), slow: slow.clone() };
    let spawned = host.inner.spawned.clone();
    let mut plugin = SecurityPlugin::new(Box::new(host));
    if !settings.is_null() {
        plugin.settings = settings;
    }
    (Server::new(plugin), slow, spawned)
}

/// A repository with a committed `.env`.
pub(super) fn with_env() -> Lab {
    let lab = repo();
    write(&lab, ".env", "API_URL=https://example.test\n");
    commit_all(&lab);
    lab
}

pub(super) fn has_env(answer: &Value) -> bool {
    kinds(answer).contains(&("committed".to_owned(), ".env".to_owned(), None))
}

pub(super) fn count(slow: &Shared, what: impl Fn(&[String]) -> bool) -> usize {
    slow.borrow().asked.iter().filter(|(args, _)| what(args)).count()
}

pub(super) fn findings(p: &mut Server<SecurityPlugin>, params: Value) -> Value {
    handler(p, "findings", params).unwrap()
}

#[test]
fn checks_that_outlast_their_tick_go_on_at_the_next_one_and_find_the_leak() {
    let lab = with_env();
    let (mut p, slow) = slow_plugin(&lab, 1);
    assert_eq!(findings(&mut p, json!({}))["checks"]["state"], "running");

    tick(&mut p);
    let between = findings(&mut p, json!({}));
    assert_eq!(between["checks"]["state"], "running", "{between}");
    assert_eq!(between["checks"]["reading"], "repository");
    assert!(between["checks"].get("finishedAt").is_none(), "never read, yet said read: {between}");
    assert_eq!(between["findings"], json!([]), "a part of the checks was shown as their result");

    tick(&mut p);
    let read = findings(&mut p, json!({}));
    assert!(has_env(&read), "{read}");
    assert_ne!(read["checks"]["reading"], "repository");
    assert_eq!(count(&slow, grep_head), 2, "the command that ran out of time was not tried again");
    // Every git command, a tick's or a handler's, is stopped by the plugin well before the runner's 15 s.
    let longest = slow.borrow().asked.iter().map(|(_, ms)| *ms).max().unwrap();
    assert!(longest <= 12_000, "a git command was given {longest} ms");
}

#[test]
fn a_command_that_runs_out_of_time_twice_fails_the_checks_plainly_and_is_not_tried_again() {
    let lab = with_env();
    let (mut p, slow) = slow_plugin(&lab, usize::MAX);
    findings(&mut p, json!({}));
    tick(&mut p);
    tick(&mut p);

    let failed = findings(&mut p, json!({}));
    assert_eq!(failed["checks"]["state"], "failed", "{failed}");
    let message = failed["checks"]["message"].as_str().unwrap();
    let limit = slow.borrow().asked.iter().rev().find(|(args, _)| grep_head(args)).unwrap().1;
    assert!(message.contains("git grep"), "{message}");
    assert!(message.contains(&crate::git::seconds(limit)), "the message does not say the limit used ({limit} ms): {message}");
    assert!(message.contains("not checked"), "{message}");
    assert_eq!(failed["findings"], json!([]));

    for _ in 0..3 {
        tick(&mut p);
        findings(&mut p, json!({}));
    }
    assert_eq!(count(&slow, grep_head), 2, "tried again with no end");
    assert_eq!(findings(&mut p, json!({}))["checks"]["state"], "failed");
}

#[test]
fn opening_the_repository_out_of_time_at_two_ticks_in_a_row_fails_the_checks_plainly() {
    let lab = with_env();
    let (mut p, slow) = slow_plugin_on(&lab, 0, |args| ran(args, "--is-bare-repository"));
    findings(&mut p, json!({}));
    // Slow only in the ticks: the handlers between them open it in time.
    slow.borrow_mut().left = 1;
    tick(&mut p);
    assert_eq!(handler(&mut p, "scans", json!({})).unwrap()["checks"]["state"], "running", "given up at the first time");
    slow.borrow_mut().left = 1;
    tick(&mut p);

    let failed = handler(&mut p, "scans", json!({})).unwrap();
    assert_eq!(failed["checks"]["state"], "failed", "{failed}");
    let message = failed["checks"]["message"].as_str().unwrap();
    assert!(message.contains("git rev-parse took longer than") && message.contains("not checked"), "{message}");
}

#[test]
fn scan_again_during_the_checks_starts_them_over() {
    let lab = with_env();
    let (mut p, slow) = slow_plugin(&lab, 2);
    findings(&mut p, json!({}));
    tick(&mut p);
    let listed = count(&slow, |args| ran(args, "ls-files"));

    assert_eq!(findings(&mut p, json!({ "refresh": true }))["checks"]["state"], "running");
    tick(&mut p);
    // Over from the first step, and the command that runs out again is a first time for these checks.
    assert_eq!(count(&slow, |args| ran(args, "ls-files")), listed + 2);
    // Read by the poll, which asks for nothing: what the checks are doing, not a new request.
    assert_eq!(handler(&mut p, "scans", json!({})).unwrap()["checks"]["state"], "running");
    tick(&mut p);
    assert!(has_env(&findings(&mut p, json!({}))));
}

#[test]
fn checks_cut_short_by_a_restart_stay_unread_until_scan_again_reads_them() {
    let lab = with_env();
    let store = lab.ws().join(".git").join("papote-security");
    std::fs::create_dir_all(&store).unwrap();
    std::fs::write(store.join(crate::checks::MARKER), "{}").unwrap();
    let (mut p, slow) = slow_plugin(&lab, 0);

    let cut = findings(&mut p, json!({}));
    tick(&mut p);
    assert_eq!(cut["checks"]["state"], "interrupted");
    assert_eq!(cut["findings"], json!([]));
    assert_eq!(count(&slow, grep_head), 0, "the checks ran again on their own");

    findings(&mut p, json!({ "refresh": true }));
    tick(&mut p);
    let read = findings(&mut p, json!({}));
    assert!(has_env(&read), "{read}");
    assert_ne!(read["checks"]["state"], "interrupted");
}

#[test]
fn checks_read_again_keep_the_earlier_read_and_say_when_it_ended() {
    let lab = with_env();
    let (mut p, _) = slow_plugin(&lab, 0);
    findings(&mut p, json!({}));
    for _ in 0..3 {
        tick(&mut p);
    }
    let done = findings(&mut p, json!({}));
    assert_eq!(done["checks"]["state"], "done", "{done}");

    let again = findings(&mut p, json!({ "refresh": true }));
    assert_eq!(again["checks"]["state"], "running");
    assert_eq!(again["checks"]["reading"], "repository");
    assert_eq!(again["checks"]["finishedAt"], done["checks"]["finishedAt"]);
    assert!(has_env(&again), "the earlier read is no longer shown: {again}");
}

#[test]
fn an_agents_scan_drops_the_checks_under_way() {
    let lab = with_env();
    let (mut p, slow) = slow_plugin(&lab, 1);
    findings(&mut p, json!({}));
    tick(&mut p);

    let scanned = call(&mut p, "scan", json!({})).unwrap();
    assert!(has_env(&scanned), "{scanned}");
    assert!(scanned["checks"]["state"].is_string(), "scan does not say the checks' state: {scanned}");
    assert_ne!(scanned["checks"]["reading"], "repository");
    let listed = count(&slow, |args| ran(args, "ls-files"));
    tick(&mut p);
    assert_eq!(count(&slow, |args| ran(args, "ls-files")), listed, "the dropped checks ran on");
}

#[test]
fn scan_says_first_which_scanners_that_are_on_have_not_read_the_commit_and_counts_none_for_them() {
    let lab = repo();
    let (mut first, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[("gitleaks", None)]);
    call(&mut first, "scan", json!({ "start": ["gitleaks"] })).unwrap();
    drop(first);

    let (mut restarted, _) = plugin_with(&lab, json!({ "gitleaks": true }), &[]);
    let after = call(&mut restarted, "scan", json!({})).unwrap();

    let gitleaks = scan_state(&after, "gitleaks");
    assert_eq!(gitleaks["state"], "interrupted");
    assert!(gitleaks.get("findings").is_none(), "an interrupted run counts findings: {gitleaks}");
    let note = after["notes"][0].as_str().unwrap();
    assert!(note.contains("Gitleaks (interrupted)") && note.contains("all clear"), "{note}");
    assert!(!note.contains("Semgrep"), "a scanner that is off is named: {note}");
    assert_eq!(after["checks"]["state"], "done");
    // The tab draws the states itself: its answer does not carry the note.
    let tab = handler(&mut restarted, "findings", json!({})).unwrap();
    assert!(tab["notes"].as_array().unwrap().iter().all(|n| !n.as_str().unwrap().contains("all clear")), "{tab}");
}
