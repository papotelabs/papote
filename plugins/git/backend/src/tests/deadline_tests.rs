//! A call's time, on a clock the test moves (`Host::now`) rather than waits on. The backend
//! answers one call at a time and a view's call has 15 s from when it is sent, so a call that
//! takes its whole time makes the calls sent behind it time out: the counts of the `worktrees`
//! list share `viewed::COUNTS_MS`, past which the rows are listed without them, and a request to
//! GitHub gets what is left of the call's time, or is not sent.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use papote_plugin_sdk::Server;
use serde_json::{Value, json};

use super::finish_tests::{lab, worktree};
use super::{NativeHost, Rig, TempDir, call, handler, sh, write};
use crate::git::{Git, HTTP_NOT_SENT, Kind, WORKSPACE, deadline_in, http_timeout};
use crate::github::{self, READ_MS};
use crate::handlers::HANDLER_MS;
use crate::host::{Host, HttpRequest, HttpResponse, Run, RunError, RunOutput};
use crate::plugin::{GitPlugin, TOOL_MS};
use crate::viewed::COUNTS_MS;

/// The argument only the counts' `git status` of a worktree carries (`viewed::counts`).
const COUNTS_STATUS: &str = "--untracked-files=normal";

/// What a test reads and sets of a [`Timed`] host the plugin owns.
#[derive(Clone, Default)]
struct Clock {
    /// How far the host's clock is ahead of the real one.
    ahead: Rc<Cell<Duration>>,
    /// The runs that take time: a run with the argument takes that long of the clock.
    costs: Rc<RefCell<Vec<(&'static str, Duration)>>>,
    /// The runs of each argument of `costs` so far.
    runs: Rc<Cell<u32>>,
    /// The requests sent, each answered with an empty list.
    requests: Rc<RefCell<Vec<HttpRequest>>>,
    /// The real time the runs took, which the host's clock leaves out: a run takes only its cost,
    /// so a loaded machine (the whole suite spawning git at once) moves no deadline.
    real: Rc<Cell<Duration>>,
}

impl Clock {
    fn costs(&self, argument: &'static str, ms: u64) {
        self.costs.borrow_mut().push((argument, Duration::from_millis(ms)));
    }

    /// Back to the real time, no run counted.
    fn reset(&self) {
        self.ahead.set(Duration::ZERO);
        self.real.set(Duration::ZERO);
        self.runs.set(0);
    }
}

/// The lab's host, where a run takes the time the test says without anyone waiting.
struct Timed {
    inner: NativeHost,
    clock: Clock,
}

impl Host for Timed {
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError> {
        let started = Instant::now();
        let output = self.inner.git(run);
        self.clock.real.set(self.clock.real.get() + started.elapsed());
        for (argument, cost) in self.clock.costs.borrow().iter() {
            if run.args.iter().any(|a| a == argument) {
                self.clock.runs.set(self.clock.runs.get() + 1);
                self.clock.ahead.set(self.clock.ahead.get() + *cost);
            }
        }
        output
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
    fn http(&mut self, request: &HttpRequest) -> Result<HttpResponse, String> {
        self.clock.requests.borrow_mut().push(request.clone());
        Ok(HttpResponse { status: 200, body: b"[]".to_vec() })
    }
    fn now(&self) -> Instant {
        Instant::now() + self.clock.ahead.get() - self.clock.real.get()
    }
}

fn timed(lab: &TempDir) -> (Timed, Clock) {
    let clock = Clock::default();
    (Timed { inner: NativeHost::new(lab), clock: clock.clone() }, clock)
}

fn rig(lab: &TempDir) -> (Rig, Clock) {
    let (host, clock) = timed(lab);
    (Server::new(GitPlugin::new(Box::new(host))), clock)
}

fn counted(row: &Value) -> (bool, bool) {
    (row["ahead"].is_u64(), row["changed"].is_u64())
}

#[test]
fn worktrees_lists_every_row_and_leaves_out_the_counts_past_their_time() {
    let lab = lab();
    let (mut p, clock) = rig(&lab);
    let wt = worktree(&mut p, &lab);
    write(&wt, "new.txt", "new\n");
    for (conversation, title) in [("c_2", "Second"), ("c_3", "Third")] {
        handler(&mut p, "worktree.create", json!({ "conversation": conversation, "title": title, "workspaceFolder": "x" })).unwrap();
    }
    // The first row's status alone takes more than the counts have.
    clock.costs(COUNTS_STATUS, COUNTS_MS + 1_000);
    clock.reset();
    let answer = handler(&mut p, "worktrees", json!({})).unwrap();
    let rows = answer["worktrees"].as_array().unwrap();
    // The list is whole: every worktree, with its title, its branch and its folder.
    assert_eq!((answer["state"].as_str(), answer["total"].as_u64(), rows.len()), (Some("ok"), Some(3), 3), "{answer}");
    let mut titles: Vec<&str> = rows.iter().filter_map(|r| r["title"].as_str()).collect();
    titles.sort_unstable();
    assert_eq!(titles, ["Fix", "Second", "Third"]);
    assert!(rows.iter().all(|r| r["branch"].is_string() && r["slug"].is_string() && r["gone"] == json!(false)), "{answer}");
    // The first row is counted, the later ones are not, and no git ran for them.
    assert_eq!(rows.iter().map(counted).collect::<Vec<_>>(), [(true, true), (false, false), (false, false)], "{answer}");
    assert!(rows[1..].iter().all(|r| r["ahead"].is_null() && r["changed"].is_null()), "{answer}");
    assert_eq!(clock.runs.get(), 1);

    // The counts' time is theirs alone: asked again within it, every row is counted.
    clock.costs.borrow_mut().clear();
    clock.costs(COUNTS_STATUS, 100);
    clock.reset();
    let answer = handler(&mut p, "worktrees", json!({})).unwrap();
    assert!(answer["worktrees"].as_array().unwrap().iter().all(|r| counted(r) == (true, true)), "{answer}");
    assert_eq!(clock.runs.get(), 3);
}

#[test]
fn worktrees_gives_the_one_row_asked_for_the_calls_whole_time() {
    let lab = lab();
    let (mut p, clock) = rig(&lab);
    let wt = worktree(&mut p, &lab);
    write(&wt, "new.txt", "new\n");
    clock.costs(COUNTS_STATUS, COUNTS_MS + 1_000);
    clock.reset();
    let answer = handler(&mut p, "worktrees", json!({ "only": "fix" })).unwrap();
    assert_eq!((answer["worktrees"][0]["ahead"].as_u64(), answer["worktrees"][0]["changed"].as_u64()), (Some(0), Some(1)), "{answer}");
}

#[test]
fn a_part_of_a_call_never_ends_later_than_the_call() {
    let lab = TempDir::new();
    let (mut host, clock) = timed(&lab);
    let end = deadline_in(1_000);
    let git = Git::new(&mut host, WORKSPACE, Vec::new(), 15_000).until(Some(end));
    assert_eq!(git.sooner(60_000), end);
    assert!(git.sooner(10) < end);
    assert!(!git.spent());
    // The clock moved past the call's end: nothing is left, and a run would not start.
    clock.ahead.set(Duration::from_secs(2));
    assert_eq!((git.time_left(), git.spent(), git.sooner(60_000)), (Some(Duration::ZERO), true, end));
    // A call with no deadline has all the time, whatever the clock says.
    let free = Git::new(&mut host, WORKSPACE, Vec::new(), 15_000);
    assert_eq!((free.time_left(), free.spent(), free.deadline()), (None, false, None));
}

#[test]
fn a_request_gets_what_is_left_of_the_calls_time_less_a_margin() {
    let left = |ms: u64| Some(Duration::from_millis(ms));
    // No deadline, or more time left than it asks for: as asked.
    assert_eq!(http_timeout(10_000, None), Some(10_000));
    assert_eq!(http_timeout(10_000, left(12_000)), Some(10_000));
    assert_eq!(http_timeout(10_000, left(10_500)), Some(10_000));
    // Less: what is left, less the 500 ms the answer takes to go back.
    assert_eq!(http_timeout(10_000, left(10_499)), Some(9_999));
    assert_eq!(http_timeout(10_000, left(4_000)), Some(3_500));
    assert_eq!(http_timeout(10_000, left(1_500)), Some(1_000));
    // Under a second for it: not sent.
    assert_eq!(http_timeout(10_000, left(1_499)), None);
    assert_eq!(http_timeout(10_000, left(0)), None);
}

fn request() -> HttpRequest {
    github::request("https://api.github.com/repos/ada/x/pulls".to_owned(), None, READ_MS)
}

#[test]
fn git_sends_a_request_with_the_time_left_and_not_at_all_with_none() {
    let lab = TempDir::new();
    let (mut host, clock) = timed(&lab);
    let sent = clock.requests.clone();
    let mut git = Git::new(&mut host, WORKSPACE, Vec::new(), 15_000).until(Some(deadline_in(HANDLER_MS)));
    // The call's 12 s cover the request's 10 s: sent as it is.
    assert_eq!(git.http(&request()).map(|r| r.status), Ok(200));
    assert_eq!(sent.borrow()[0], request());
    // 8 s of git first: the request has the 4 s left, less the margin.
    clock.ahead.set(Duration::from_secs(8));
    assert_eq!(git.http(&request()).map(|r| r.status), Ok(200));
    let given = sent.borrow()[1].timeout_ms;
    assert!((1_000..=3_500).contains(&given), "{given}");
    assert_eq!(HttpRequest { timeout_ms: READ_MS, ..sent.borrow()[1].clone() }, request(), "only its time changed");
    // 11 s of git: the request is not sent, and the refusal says so.
    clock.ahead.set(Duration::from_secs(11));
    let error = git.http(&request()).unwrap_err();
    assert!(error.starts_with(HTTP_NOT_SENT), "{error}");
    assert_eq!((sent.borrow().len(), git.refused), (2, Some(Kind::Timeout)));
    for create in [false, true] {
        let refusal = github::unanswered(&error, create);
        assert_eq!(refusal["reason"], "timeout", "{refusal}");
        let message = refusal["message"].as_str().unwrap();
        assert!(message.starts_with("GitHub was not asked") && message.contains("Nothing was sent") && !message.contains("may have been opened"), "{message}");
    }
    // A call with no deadline (a tool's) sends it as it is, whatever the clock says.
    let mut free = Git::new(&mut host, WORKSPACE, Vec::new(), 15_000);
    assert_eq!(free.http(&request()).map(|r| r.status), Ok(200));
    assert_eq!(sent.borrow()[2], request());
}

#[test]
fn a_tool_call_has_one_deadline_for_all_its_git_commands() {
    let lab = lab();
    let (mut p, clock) = rig(&lab);
    // In time, the call works (and the workspace's path is known).
    assert!(call(&mut p, "status", json!({})).is_ok());
    // The first git command of the next call takes the 110 s: the ones after it do not run.
    clock.costs("rev-parse", TOOL_MS + 1_000);
    clock.reset();
    let error = call(&mut p, "status", json!({})).unwrap_err();
    assert!(error.to_lowercase().contains("time"), "{error}");
    assert_eq!(clock.runs.get(), 1, "only the command that took the time ran");
}

#[test]
fn review_pulls_answers_a_timeout_itself_when_git_took_the_calls_time() {
    let lab = lab();
    sh(&lab.ws(), &["remote", "add", "origin", "https://github.com/ada/x.git"]);
    let (mut p, clock) = rig(&lab);
    // In time: GitHub is asked, with the 10 s a read has.
    let answer = handler(&mut p, "review.pulls", json!({})).unwrap();
    assert_eq!(
        (answer["state"].as_str(), answer["repository"].as_str(), answer["pulls"].as_array().map(Vec::len)),
        (Some("ok"), Some("ada/x"), Some(0)),
        "{answer}"
    );
    assert_eq!(clock.requests.borrow()[0].timeout_ms, READ_MS);
    // Reading the remote's URLs took 8 of the call's 12 s: GitHub has under 4 s to answer.
    clock.costs("get-url", 8_000);
    clock.reset();
    assert_eq!(handler(&mut p, "review.pulls", json!({})).unwrap()["state"], "ok");
    let given = clock.requests.borrow()[1].timeout_ms;
    assert!((1_000..=3_500).contains(&given), "{given}");
    // It took 11 s: GitHub is not asked, and the pane is told why, not left to the core's timeout.
    clock.costs.borrow_mut().clear();
    clock.costs("get-url", 11_000);
    clock.reset();
    let answer = handler(&mut p, "review.pulls", json!({})).unwrap();
    assert_eq!((answer["state"].as_str(), answer["reason"].as_str()), (Some("refused"), Some("timeout")), "{answer}");
    assert!(answer["message"].as_str().unwrap().starts_with("GitHub was not asked"), "{answer}");
    assert_eq!(clock.requests.borrow().len(), 2);
}
