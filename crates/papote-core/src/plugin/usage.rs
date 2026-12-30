//! Usage counts (wiki: Plugin sandbox › the `activity` report; Plugin runtime › Network): totals
//! over a workspace's Activity log, per plugin, over a window of time, for `activity.usage`.
//!
//! They are computed from the log itself (SQLite in the server, [`tally`] in the fakes), so they
//! cover what the log keeps: an entry pruned by the workspace's retention is no longer counted,
//! and "all" means all that is retained. What each total counts, from each entry's interface
//! and outcome:
//!
//! | Total | Entries | `count` | `bytes` |
//! |---|---|---|---|
//! | `network` | `http`, `sockets`, allowed | requests and connections | moved |
//! | `proxy` | `proxy`, allowed: a connection a plugin's program made through the core proxy | connections | moved |
//! | `programs` | `process`, allowed | runs (the reports whose reason is `started`) | read of their outputs |
//! | `secrets` | `secrets`, allowed | reads | 0 |
//! | `files` | `filesystem`, allowed | uses (folded reports count each use) | as reported |
//! | `refusals` | any interface, refused | refusals (folded ones too) | as reported |
//! | `failures` | any interface, failed (a program missing, a host that does not answer) | failures | as reported |
//!
//! Entries of the interface `grant` (an **Always allow**, a revoke: [`super::grant_log`]) are
//! not uses and count nowhere.

use super::activity::{ActivityInterface, ActivityOutcome, PROCESS_STARTED};
use super::activity_log::ActivityEntry;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use ts_rs::TS;

/// One day in milliseconds.
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

/// The time a usage total covers, ending now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub enum UsageWindow {
    /// The last 24 hours.
    #[serde(rename = "24h")]
    Day,
    /// The last 7 days.
    #[serde(rename = "7d")]
    Week,
    /// Everything the log retains (the workspace's `activityKeepDays` and
    /// `activityMaxEntries`).
    #[serde(rename = "all")]
    All,
}

impl UsageWindow {
    /// The first time counted, `now` being now; `None` for [`UsageWindow::All`].
    pub fn since(self, now: Timestamp) -> Option<Timestamp> {
        let days = match self {
            Self::Day => 1,
            Self::Week => 7,
            Self::All => return None,
        };
        Some(Timestamp(now.0.saturating_sub(days * DAY_MS)))
    }
}

/// How many, and how many bytes.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct Tally {
    /// Uses counted.
    #[ts(type = "number")]
    pub count: u64,
    /// Bytes they moved, when known.
    #[ts(type = "number")]
    pub bytes: u64,
}

impl Tally {
    fn add(&mut self, count: u64, bytes: u64) {
        self.count = self.count.saturating_add(count);
        self.bytes = self.bytes.saturating_add(bytes);
    }
}

/// One plugin's totals in a workspace over a window (the module's table says what each counts).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginUsage {
    /// Its id, or `papote` for the core's own command tool.
    pub plugin: String,
    /// Requests (`wasi:http`) and connections (`wasi:sockets`) of its own code.
    pub network: Tally,
    /// Connections its programs made through the core proxy.
    pub proxy: Tally,
    /// Programs it ran.
    pub programs: Tally,
    /// Secrets it read.
    pub secrets: Tally,
    /// File and folder uses.
    pub files: Tally,
    /// Refused uses.
    pub refusals: Tally,
    /// Uses that were allowed and could not be done.
    pub failures: Tally,
}

/// The totals of `entries` (any order), per plugin, sorted by plugin id: the reference the
/// SQLite query is checked against, and the fake store's answer.
pub fn tally<'a>(entries: impl IntoIterator<Item = &'a ActivityEntry>) -> Vec<PluginUsage> {
    let mut out: BTreeMap<String, PluginUsage> = BTreeMap::new();
    for e in entries {
        let a = &e.activity;
        // A change of the grant is not a use: it counts nowhere, and gives its plugin no row.
        // Nor is the core's record of what agents, the person and plugins' events did.
        if a.interface == ActivityInterface::Grant || a.interface.is_core_record() {
            continue;
        }
        let usage = out
            .entry(a.plugin.as_str().to_owned())
            .or_insert_with(|| PluginUsage {
                plugin: a.plugin.as_str().to_owned(),
                ..PluginUsage::default()
            });
        match a.outcome {
            ActivityOutcome::Refused => usage.refusals.add(a.count, a.bytes),
            ActivityOutcome::Failed => usage.failures.add(a.count, a.bytes),
            ActivityOutcome::Revoked => {}
            ActivityOutcome::Allowed => match a.interface {
                ActivityInterface::Grant => {}
                // An outside server's call is no host use of a plugin: no total of its own yet.
                ActivityInterface::Mcp => {}
                // A tag on a conversation is no use of the machine either.
                ActivityInterface::Conversation => {}
                // Nor is a question to the person.
                ActivityInterface::Confirm => {}
                // Nor is a word to the person.
                ActivityInterface::Notify => {}
                // Nor is a list of automations: their runs cost in the conversations' usage.
                ActivityInterface::Automation => {}
                // A request to a model has its cost in the entry itself: no plugin total.
                ActivityInterface::Model => {}
                // Skipped above.
                ActivityInterface::Tool
                | ActivityInterface::Request
                | ActivityInterface::User
                | ActivityInterface::Event => {}
                ActivityInterface::Http | ActivityInterface::Sockets => {
                    usage.network.add(a.count, a.bytes)
                }
                ActivityInterface::Proxy => usage.proxy.add(a.count, a.bytes),
                ActivityInterface::Process => {
                    let started = a.reason.as_deref() == Some(PROCESS_STARTED);
                    usage
                        .programs
                        .add(if started { a.count } else { 0 }, a.bytes);
                }
                ActivityInterface::Secrets => usage.secrets.add(a.count, a.bytes),
                ActivityInterface::Filesystem => usage.files.add(a.count, a.bytes),
            },
        }
    }
    out.into_values().collect()
}

#[cfg(test)]
#[path = "usage_tests.rs"]
mod tests;
