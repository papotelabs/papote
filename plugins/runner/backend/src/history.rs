//! The history of runs (wiki: Runner plugin, Logs and history): `${data}/history.json`, a
//! record per run the plugin has seen, live or ended, oldest first:
//!
//! ```json
//! { "version": 1, "runs": [
//!   { "id": "x_…", "script": "dev", "owner": { "kind": "agent", "conversation": "c_…", "title": "Fix login" },
//!     "startedAt": 1764860000000, "endedAt": 1764863600000, "state": "stopped", "exitCode": null,
//!     "bytes": 48211, "dropped": 0, "log": "kept", "logSize": 52110, "endedOnRestart": false } ] }
//! ```
//!
//! A run the core stopped itself keeps its `stoppedBy` (`worktree-end`: its folder's
//! conversation ended); a worktree run keeps `worktree` and `runName` ([`crate::worktree`]).
//!
//! A run is added when the pump first sees it, with no `endedAt`; it is ended when its log is
//! stored to its end. One with no end that the core no longer holds, found when the plugin
//! starts, **ended when Papote restarted** (`endedOnRestart`, `state` `stopped`, `endedAt` its
//! last output). `log` is `removed` once its file went (rotation or **Delete log**); the row stays.
//!
//! [`rotate`] keeps `historyRuns`, `logKeepDays` and `logKeepMiB` ([`Keep`]).

use crate::file::write_atomic;
use serde_json::{Value, json};
use std::io::ErrorKind;
use std::path::PathBuf;

/// The file's name in the data folder.
pub const FILE: &str = "history.json";
const FORMAT: u64 = 1;
const DAY_MS: u64 = 24 * 60 * 60 * 1000;
const MIB: u64 = 1024 * 1024;

/// The settings that bound the history (wiki: Runner plugin, Settings).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keep {
    /// `historyRuns`: runs kept.
    pub runs: usize,
    /// `logKeepDays`: an ended run's log is removed after this.
    pub days: u64,
    /// `logKeepMiB`: all stored logs together.
    pub mib: u64,
}

impl Default for Keep {
    fn default() -> Keep {
        Keep { runs: 50, days: 14, mib: 256 }
    }
}

impl Keep {
    /// The settings as Papote resolved them; a missing or wrong value keeps its default.
    pub fn from_settings(values: &Value) -> Keep {
        let d = Keep::default();
        let int = |key: &str, min: u64, max: u64, default: u64| values[key].as_u64().filter(|v| (min..=max).contains(v)).unwrap_or(default);
        Keep { runs: int("historyRuns", 10, 500, d.runs as u64) as usize, days: int("logKeepDays", 1, 365, d.days), mib: int("logKeepMiB", 16, 4096, d.mib) }
    }
}

/// Whether a history record has ended.
pub fn has_ended(r: &Value) -> bool {
    r["endedAt"].is_u64() || r["endedOnRestart"] == true
}

/// Whether its log file is kept.
pub fn log_kept(r: &Value) -> bool {
    r["log"] != "removed"
}

/// A new record for a run record of the core. A worktree run's record keeps its label
/// ([`crate::worktree`]: `script` its script's name, `worktree` and `runName`), so its row stays
/// its script's whatever becomes of the folder.
pub fn record_of(run: &Value) -> Value {
    let mut r = json!({
        "id": run["id"], "script": run["script"], "owner": run["owner"], "startedAt": run["startedAt"],
        "state": run["state"], "bytes": run["logBytes"].as_u64().unwrap_or(0), "dropped": run["dropped"].as_u64().unwrap_or(0),
        "log": "kept", "logSize": 0,
    });
    if r["owner"].is_null() {
        r["owner"] = json!({ "kind": "person" });
    }
    for key in LABELS {
        if let Some(v) = run.get(key).filter(|v| v.is_string()) {
            r[key] = v.clone();
        }
    }
    r
}

/// What a record keeps of a run record of the core when it has them: a worktree run's label, and
/// `stoppedBy`, set when Papote stopped the run itself (`worktree-end`).
const LABELS: [&str; 3] = ["worktree", "runName", "stoppedBy"];

/// `record`'s end, from the core's ended run record `run`: `state`, `endedAt`, `exitCode` and
/// `stoppedBy` when it has one.
pub fn end_with(record: &mut Value, run: &Value) {
    for key in ["state", "endedAt", "exitCode"] {
        record[key] = run[key].clone();
    }
    if let Some(by) = run.get("stoppedBy").filter(|v| v.is_string()) {
        record["stoppedBy"] = by.clone();
    }
}

/// The history as the tab shows a run: a run record of the core's shape, plus `log`, `logSize`
/// and `endedOnRestart`, and a worktree run's `worktree` and `runName`, and `stoppedBy`.
pub fn as_run(r: &Value) -> Value {
    let mut run = json!({
        "id": r["id"], "script": r["script"], "owner": r["owner"], "state": r["state"], "pid": null,
        "startedAt": r["startedAt"], "endedAt": r["endedAt"], "exitCode": r["exitCode"],
        "logBytes": r["bytes"], "dropped": r["dropped"], "log": r["log"], "logSize": r["logSize"],
        "endedOnRestart": r["endedOnRestart"] == true,
    });
    for key in LABELS {
        if let Some(v) = r.get(key).filter(|v| v.is_string()) {
            run[key] = v.clone();
        }
    }
    run
}

/// What [`rotate`] did: the runs dropped from the history, and those whose log file went.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Rotated {
    pub dropped: Vec<String>,
    pub logs_removed: Vec<String>,
}

impl Rotated {
    pub fn is_empty(&self) -> bool {
        self.dropped.is_empty() && self.logs_removed.is_empty()
    }
}

/// Applies `keep` to `runs` (oldest first) at `now`: past `keep.runs`, the oldest ended runs
/// go with their logs; an ended run's log older than `keep.days`, then the oldest ended runs'
/// logs while all of them weigh more than `keep.mib`, go and leave the row marked removed. A live
/// run is never touched. The files are the caller's to remove.
pub fn rotate(runs: &mut Vec<Value>, keep: Keep, now: u64) -> Rotated {
    let mut out = Rotated::default();
    let mut excess = runs.len().saturating_sub(keep.runs);
    runs.retain(|r| {
        if excess > 0 && has_ended(r) {
            excess -= 1;
            out.dropped.push(r["id"].as_str().unwrap_or_default().to_owned());
            return false;
        }
        true
    });
    let old = now.saturating_sub(keep.days * DAY_MS);
    let mut total: u64 = runs.iter().filter(|r| log_kept(r)).map(|r| r["logSize"].as_u64().unwrap_or(0)).sum();
    for r in runs.iter_mut() {
        if !has_ended(r) || !log_kept(r) {
            continue;
        }
        let ended = r["endedAt"].as_u64().or_else(|| r["startedAt"].as_u64()).unwrap_or(0);
        if ended < old || total > keep.mib * MIB {
            total = total.saturating_sub(r["logSize"].as_u64().unwrap_or(0));
            r["log"] = json!("removed");
            out.logs_removed.push(r["id"].as_str().unwrap_or_default().to_owned());
        }
    }
    out
}

/// The history file, in the data folder.
pub struct History {
    dir: PathBuf,
}

impl History {
    pub fn new(data: impl Into<PathBuf>) -> History {
        History { dir: data.into() }
    }

    /// The records, oldest first; none when the file is missing or cannot be read (logged).
    pub fn read(&self) -> Vec<Value> {
        let text = match std::fs::read_to_string(self.dir.join(FILE)) {
            Ok(t) => t,
            Err(e) if e.kind() == ErrorKind::NotFound => return Vec::new(),
            Err(e) => {
                eprintln!("runner: could not read {FILE}: {e}");
                return Vec::new();
            }
        };
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match (v["version"].as_u64(), v["runs"].as_array()) {
            (Some(FORMAT), Some(runs)) => runs.iter().filter(|r| r["id"].is_string() && r["script"].is_string()).cloned().collect(),
            _ => {
                eprintln!("runner: {FILE} is not a format this version reads; the history starts again");
                Vec::new()
            }
        }
    }

    pub fn write(&self, runs: &[Value]) -> Result<(), String> {
        let text = serde_json::to_string(&json!({ "version": FORMAT, "runs": runs })).unwrap_or_default();
        write_atomic(&self.dir, FILE, text.as_bytes()).map_err(|e| format!("could not write the history: {e}"))
    }
}

#[cfg(test)]
#[path = "history_tests.rs"]
mod tests;
