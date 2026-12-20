//! The built-in checks and the history read for the tab (wiki: Security plugin › The tab), run by
//! the jobs timer rather than in a handler. A handler has 15 s and the component is restarted past
//! it, killing every running scanner; the checks run eight git commands and the history can take
//! minutes. So the tab's handlers only answer what is kept here and ask for a read
//! ([`Checks::request`]); each tick then runs the checks, or reads the history for a few seconds,
//! [`TICK_BATCH`] commits per `git log`, until it is read.
//!
//! A tick that is cut short (the component restarted) leaves [`MARKER`] in the store: the tab then
//! says the checks were interrupted and does not start them again on its own.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::git::{Git, Repo};
use crate::history::{self, Outcome};
use crate::leaks;
use crate::report::Report;

/// Commits one `git log` reads in a tick: a batch is not cut, so it is kept small.
pub const TICK_BATCH: usize = 20;

/// The file whose presence says a tick of checks was under way.
pub const MARKER: &str = "checks.running";

/// The history's state between calls, read from disk the first time, and how long one `scan`
/// (the agent's, 120 s) reads it.
pub struct History {
    pub state: Option<history::State>,
    pub budget: Duration,
}

impl Default for History {
    fn default() -> Self {
        Self { state: None, budget: history::BUDGET }
    }
}

impl History {
    /// The state, loaded from `path` the first time.
    pub fn state(&mut self, path: &Path) -> &mut history::State {
        self.state.get_or_insert_with(|| history::load(path))
    }
}

/// The last built-in checks, and when they ended.
struct Checked {
    report: Report,
    finished_at: u64,
}

#[derive(Default)]
pub struct Checks {
    pub history: History,
    last: Option<Checked>,
    /// The built-in checks run at the next tick.
    due: bool,
    /// The history is read on, a slice a tick.
    reading: bool,
    /// Why the last read stopped (the repository could not be read, a git command failed).
    failed: Option<String>,
}

/// Whether the setting `history` lets the history be read.
pub fn history_wanted(settings: &Value) -> bool {
    settings["history"].as_bool().unwrap_or(true)
}

impl Checks {
    /// Whether work is left for the timer.
    pub fn is_busy(&self) -> bool {
        self.due || self.reading
    }

    /// Whether checks have run in this component's life.
    pub fn has_run(&self) -> bool {
        self.last.is_some()
    }

    /// When the last checks ended, if they ran in this component's life.
    pub fn finished_at(&self) -> Option<u64> {
        self.last.as_ref().map(|last| last.finished_at)
    }

    /// Asks the timer to run the checks again, then to read on in the history when `history`.
    pub fn request(&mut self, history: bool) {
        self.due = true;
        self.reading = history;
        self.failed = None;
        if !history {
            crate::activity::history(None);
        }
    }

    /// Keeps the checks a `scan` just ran, so the tab shows them.
    pub fn store(&mut self, report: &Report) {
        self.last = Some(Checked { report: report.clone(), finished_at: crate::store::now_ms() });
        self.due = false;
    }

    /// Nothing can be read now: the work is dropped, and `why` is said.
    pub fn fail(&mut self, why: &str) {
        self.due = false;
        self.reading = false;
        self.failed = Some(why.to_owned());
        // Nothing reads the history on: it is no longer shown as being read.
        crate::activity::history(None);
    }

    /// One tick's work: the built-in checks when due, else the history until `until`. `store` is
    /// `<git dir>/papote-security`, where the marker goes.
    pub fn tick(&mut self, git: &mut Git, root: &Path, repo: &Repo, store: &Path, until: Instant) {
        if !self.is_busy() {
            return;
        }
        let marker = store.join(MARKER);
        let _ = crate::store::write_atomic(&marker, b"{}");
        if self.due {
            self.due = false;
            match leaks::inspect(git, root, repo) {
                Ok(report) => self.store(&report),
                Err(why) => self.fail(&why),
            }
        } else if let Some(current) = self.last.as_ref().map(|last| last.report.current.clone()) {
            let path = history::state_path(root, repo);
            let state = self.history.state(&path);
            match history::read(git, repo, &path, state, &current, until, TICK_BATCH) {
                Ok(_) => self.reading = !state.pending.is_empty(),
                Err(why) => self.fail(&format!("The history could not be read: {why}")),
            }
        } else {
            self.reading = false;
        }
        let _ = std::fs::remove_file(&marker);
    }

    /// The last checks' report with what the history has been read for so far (from its state, no
    /// git), and the notes saying what is not known yet. Empty before the first checks.
    pub fn report(&mut self, root: &Path, repo: &Repo, settings: &Value) -> Report {
        let Some(last) = &self.last else {
            return Report::default();
        };
        let mut report = last.report.clone();
        if !history_wanted(settings) {
            report.notes.insert(
                0,
                "The history was not read (the setting Read the history is off): a token added by a past commit and removed since is not listed.".to_owned(),
            );
            return report;
        }
        let current = report.current.clone();
        let state = self.history.state(&history::state_path(root, repo));
        let Outcome { findings, truncated, mut notes } = history::answer(state, &current, None);
        report.findings.extend(findings);
        report.truncated |= truncated;
        notes.append(&mut report.notes);
        report.notes = notes;
        report
    }

    /// What the tab says of the checks: `running`, `done` (with when), `failed` (with why),
    /// `interrupted` (a tick was cut short) or `notRun`; and the history's progress.
    pub fn status(&mut self, root: &Path, repo: &Repo, store: &Path) -> Value {
        let mut status = match (&self.failed, &self.last) {
            _ if self.due => json!({ "state": "running" }),
            (Some(why), _) => json!({ "state": "failed", "message": why }),
            _ if self.interrupted(store) => json!({ "state": "interrupted" }),
            (None, Some(last)) => json!({ "state": if self.reading { "running" } else { "done" }, "finishedAt": last.finished_at }),
            (None, None) => json!({ "state": "notRun" }),
        };
        if let Some((read, total)) = history::progress(self.history.state(&history::state_path(root, repo))) {
            status["history"] = json!({ "read": read, "total": total });
        }
        status
    }

    /// Whether a tick of checks was cut short: its marker is there and no work is under way.
    pub fn interrupted(&self, store: &Path) -> bool {
        !self.is_busy() && self.last.is_none() && store.join(MARKER).is_file()
    }
}
