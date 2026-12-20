//! What Git tells the tray at the end of Papote's status bar (`papote_plugin_sdk::background`):
//! the runs that wait on a remote or walk the whole checkout, which the person would otherwise
//! not see running (a fetch, a pull, a push, opening a pull request, a pull request's commits
//! being fetched, a worktree being created or removed).
//!
//! [`Shown`] ends the activity when dropped, so a refusal or a failure on the way leaves nothing
//! in the tray. [`Shown::done`] says the work ended well: how long it took is the estimate of
//! the next one of its kind, kept in memory while the component lives (none for the first).

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;

use papote_plugin_sdk::background::{BackgroundActivity, BackgroundBegin};

thread_local! {
    /// How long the work of each kind took the last time it ended well, in milliseconds.
    static LAST: RefCell<BTreeMap<String, u64>> = const { RefCell::new(BTreeMap::new()) };
}

/// One piece of work shown in the tray until it is dropped.
#[must_use = "dropping it ends the activity at once"]
pub struct Shown {
    activity: BackgroundActivity,
    kind: String,
    started: Instant,
}

/// Shows work of `kind` (`fetch:origin`: what its duration is kept under) as `label`, a few plain
/// words ("Fetching origin"), with the duration of the last one of its kind as its estimate.
pub fn begin(kind: &str, label: impl Into<String>) -> Shown {
    let mut begin = BackgroundBegin::new(label);
    if let Some(ms) = LAST.with_borrow(|last| last.get(kind).copied()) {
        begin = begin.expected_ms(ms);
    }
    Shown { activity: begin.start(), kind: kind.to_owned(), started: Instant::now() }
}

impl Shown {
    /// Says which step it is on ("Pushing main to origin"); None shows none any more.
    pub fn step(&self, detail: Option<&str>) {
        self.activity.set_detail(detail);
    }

    /// The work ended well: its duration is the estimate of the next one of its kind.
    pub fn done(self) {
        let ms = u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX);
        LAST.with_borrow_mut(|last| last.insert(self.kind.clone(), ms));
    }
}
