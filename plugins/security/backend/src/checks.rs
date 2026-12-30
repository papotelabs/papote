//! The built-in checks and the history read for the tab (wiki: Security plugin › The tab), run by
//! the jobs timer rather than in a handler. A handler has 15 s and the component is restarted past
//! it, killing every running scanner; the checks run eight git commands and the history can take
//! minutes. So the tab's handlers only answer what is kept here and ask for a read
//! ([`Checks::request`]); each tick then runs some steps of the checks (`inspection.rs`, on at the
//! next tick until the last), then reads the history for a few seconds, [`TICK_BATCH`] commits per
//! `git log`, until it is read. Until the checks under way end, the last ones that did (if any)
//! are what is answered, with when they ended: never a part of the new ones.
//!
//! A tick that is cut short (the component restarted) leaves [`MARKER`] in the store: the tab then
//! says the checks were interrupted and does not start them again on its own. Nor after they
//! failed: Scan again asks for them.
//!
//! Checks that ended keep the commit they read: once HEAD is elsewhere (a commit, a checkout),
//! they are `outOfDate`, as a scanner's result of an older commit is, and claim no zero; what they
//! found stays shown, as of their read, until Scan again. Comparing HEAD does not see a file
//! edited or staged since they ended.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::git::{Git, Repo};
use crate::history::{self, Outcome};
use crate::inspection::Inspection;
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

/// The last built-in checks, when they ended, and the commit they read (empty with none yet).
struct Checked {
    report: Report,
    finished_at: u64,
    head: String,
}

#[derive(Default)]
pub struct Checks {
    pub history: History,
    last: Option<Checked>,
    /// The built-in checks under way, a few steps a tick; None when none are.
    inspection: Option<Inspection>,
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
        self.inspection.is_some() || self.reading
    }

    /// Whether checks have run in this component's life.
    pub fn has_run(&self) -> bool {
        self.last.is_some()
    }

    /// Whether nothing was asked of the checks in this component's life, nor cut short before it:
    /// the tab then asks for them once. Never after they failed, which would ask again and again.
    pub fn untouched(&self, store: &Path) -> bool {
        !self.has_run() && !self.is_busy() && self.failed.is_none() && !self.interrupted(store)
    }

    /// When the last checks ended, if they ran in this component's life.
    pub fn finished_at(&self) -> Option<u64> {
        self.last.as_ref().map(|last| last.finished_at)
    }

    /// Asks the timer to run the checks again, from their first step (checks under way start
    /// over), then to read on in the history when `history`.
    pub fn request(&mut self, history: bool) {
        self.inspection = Some(Inspection::default());
        self.reading = history;
        self.failed = None;
        if !history {
            crate::activity::history(None);
        }
    }

    /// Keeps the checks that just ended (a `scan`'s, or the timer's), read at the commit `head`,
    /// so the tab shows them; checks under way are dropped, and an earlier failure is over.
    pub fn store(&mut self, report: &Report, head: &str) {
        self.last = Some(Checked { report: report.clone(), finished_at: crate::store::now_ms(), head: head.to_owned() });
        self.inspection = None;
        self.failed = None;
    }

    /// Nothing can be read now: the work is dropped, and `why` is said.
    pub fn fail(&mut self, why: &str) {
        self.inspection = None;
        self.reading = false;
        self.failed = Some(why.to_owned());
        // Nothing reads the history on: it is no longer shown as being read.
        crate::activity::history(None);
    }

    /// One tick's work: steps of the built-in checks while under way, else the history, until
    /// `until`; every git command is bounded by the deadline `git` carries. `store` is
    /// `<git dir>/papote-security`, where the marker goes.
    pub fn tick(&mut self, git: &mut Git, root: &Path, repo: &Repo, store: &Path, until: Instant) {
        if !self.is_busy() {
            return;
        }
        let marker = store.join(MARKER);
        let _ = crate::store::write_atomic(&marker, b"{}");
        if let Some(inspection) = self.inspection.as_mut() {
            match inspection.run(git, root, repo, Some(until)) {
                Ok(Some(report)) => {
                    let head = inspection.head().to_owned();
                    self.store(&report, &head);
                }
                // Steps are left: the next tick goes on.
                Ok(None) => {}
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

    /// What the tab says of the checks, `head` being the commit HEAD is at now: `running` (with
    /// `reading`: `repository` while the checks are under way, `history` once they ended and the
    /// history is read on), `done`, `outOfDate` (they ended at another commit than `head`),
    /// `failed` (with why), `interrupted` (a tick was cut short) or `notRun`; `finishedAt` and
    /// `commit` (7 digits; none with no commit) whenever checks ended in this component's life,
    /// which are then what the findings are (an earlier read while the checks run again, failed or
    /// are out of date); and the history's progress.
    pub fn status(&mut self, root: &Path, repo: &Repo, store: &Path, head: &str) -> Value {
        let moved = self.last.as_ref().is_some_and(|last| last.head != head);
        let mut status = match (&self.failed, &self.last) {
            _ if self.inspection.is_some() => json!({ "state": "running", "reading": "repository" }),
            (Some(why), _) => json!({ "state": "failed", "message": why }),
            _ if self.interrupted(store) => json!({ "state": "interrupted" }),
            // Before the history: a zero of an older commit is no zero, whatever is read on.
            (None, Some(_)) if moved => json!({ "state": "outOfDate" }),
            (None, Some(_)) if self.reading => json!({ "state": "running", "reading": "history" }),
            (None, Some(_)) => json!({ "state": "done" }),
            (None, None) => json!({ "state": "notRun" }),
        };
        if let Some(last) = &self.last {
            status["finishedAt"] = json!(last.finished_at);
            if !last.head.is_empty() {
                status["commit"] = json!(last.head.chars().take(7).collect::<String>());
            }
        }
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
