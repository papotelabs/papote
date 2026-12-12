//! The disk state the handlers read, and `disk`'s answer.
//!
//! Earlier measurements are kept in memory, one sizes-by-category row each, for the 24 h change;
//! a restart of the backend starts them empty, so the change is then over a shorter span
//! (`changeSince` says from when).
//!
//! The answer (tool and handler alike; paths are absolute):
//! ```json
//! { "measuredAt": 1800000000, "nextAt": 1800000600, "tookMs": 120,
//!   "dataFolder": { "path": "C:\\…\\app.papote", "from": "commandLine", "found": true,
//!                   "size": 4200000000, "change": 176000000 },
//!   "logFolder": "C:\\…\\logs",
//!   "changeSince": 1799913600,
//!   "categories": [ { "key": "store", "inDataFolder": true, "size": 1, "items": 5, "change": 0 } ],
//!   "workspaces": [ { "folder": "C:\\work\\papote", "workspace": "dev",
//!                     "worktrees": { "size": 1, "items": 4 }, "mockups": { "size": 1, "items": 41 } } ],
//!   "inWorkspaces": 6800000000,
//!   "volume": { "mount": "C:\\", "total": 476000000000, "free": 61300000000 },
//!   "largestOver": 262144000,
//!   "largest": [ { "path": "…", "size": 1, "folder": true, "category": "worktrees" } ],
//!   "unreadable": 0 }
//! ```
//! Before the first measurement: `{ "measuredAt": null, "measuring": true }`.

use crate::disk::{Category, Item, Measurement, Part};
use crate::places::same_path;
use crate::walk::largest;
use serde_json::{Value, json};
use std::collections::{BTreeMap, VecDeque};
use std::path::PathBuf;

/// Seconds between two measurements.
pub const EVERY: u64 = 600;
/// The span of the change.
pub const CHANGE_SPAN: u64 = 24 * 3600;
/// The largest items' threshold: 250 MiB, lowered to 1% of all of Papote's storage when that
/// is less (so a small install still names its largest), never under the kept floor.
pub const LARGEST_OVER: u64 = 250 * 1024 * 1024;
/// Workspace folders kept, from tool calls' working folders.
pub const MAX_SEEN: usize = 32;

/// Sizes by category at one moment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sizes {
    pub at: u64,
    pub by: BTreeMap<Category, u64>,
}

/// What the measuring thread and the handlers share of the disk.
#[derive(Debug, Default)]
pub struct DiskState {
    pub last: Option<Measurement>,
    /// Earlier sizes, oldest first, back to the newest one at least [`CHANGE_SPAN`] old.
    pub earlier: VecDeque<Sizes>,
    /// Workspace folders tool calls showed (the root of each call's working folder), newest last.
    pub seen: Vec<PathBuf>,
    /// Set when a new folder was seen: measure without waiting the 10 minutes out.
    pub remeasure: bool,
}

impl DiskState {
    /// Keeps `m` as the last measurement and its sizes for the change.
    pub fn record(&mut self, m: Measurement) {
        let sizes = Sizes {
            at: m.at,
            by: m.parts.iter().map(|(c, p)| (*c, p.size)).collect(),
        };
        self.earlier.push_back(sizes);
        let horizon = m.at.saturating_sub(CHANGE_SPAN);
        while self.earlier.len() > 1 && self.earlier[1].at <= horizon {
            self.earlier.pop_front();
        }
        self.last = Some(m);
    }

    /// The sizes to compare with: the newest at least [`CHANGE_SPAN`] before `now`, else the
    /// oldest kept before `now`; `None` with nothing earlier.
    pub fn base(&self, now: u64) -> Option<&Sizes> {
        let horizon = now.saturating_sub(CHANGE_SPAN);
        self.earlier
            .iter()
            .rev()
            .find(|s| s.at <= horizon)
            .or_else(|| self.earlier.front().filter(|s| s.at < now))
    }

    /// A workspace's folder (the root a tool call's working folder is in, not the working folder
    /// itself, so a workspace's every folder counts once): true when it is new (then measure soon).
    pub fn saw(&mut self, folder: PathBuf) -> bool {
        if self.seen.iter().any(|f| same_path(f, &folder)) {
            return false;
        }
        if self.seen.len() == MAX_SEEN {
            self.seen.remove(0);
        }
        self.seen.push(folder);
        self.remeasure = true;
        true
    }
}

/// What `disk` asks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiskQuery {
    /// Largest items listed.
    pub largest: usize,
    /// Only this category, in `categories` and `largest`.
    pub category: Option<Category>,
}

/// `disk`'s answer.
pub fn report(state: &DiskState, q: &DiskQuery) -> Value {
    let Some(m) = &state.last else {
        return json!({ "measuredAt": null, "measuring": true });
    };
    let base = state.base(m.at);
    let change = |c: Category| -> Value {
        match base {
            Some(b) => json!(signed(m.parts[&c].size) - signed(b.by.get(&c).copied().unwrap_or(0))),
            None => Value::Null,
        }
    };
    let data_change = base.map(|b| {
        let then: u64 =
            b.by.iter()
                .filter(|(c, _)| c.in_data_folder())
                .map(|(_, s)| s)
                .sum();
        signed(m.data_folder_size()) - signed(then)
    });
    let categories: Vec<Value> = Category::ALL
        .into_iter()
        .filter(|c| q.category.is_none_or(|only| only == *c))
        .map(|c| {
            let Part { size, items } = m.parts[&c];
            json!({ "key": c.as_str(), "inDataFolder": c.in_data_folder(), "size": size,
                    "items": items, "change": change(c) })
        })
        .collect();
    let workspaces: Vec<Value> = m
        .workspaces
        .iter()
        .map(|w| {
            json!({ "folder": w.folder.display().to_string(), "workspace": w.slug,
                    "worktrees": part(w.worktrees), "mockups": part(w.mockups) })
        })
        .collect();
    let over = largest_over(m);
    let items: Vec<&Item> = m
        .items
        .iter()
        .filter(|i| q.category.is_none_or(|only| only == i.category))
        .collect();
    let listed: Vec<Value> = largest(items.iter().map(|i| &i.node), over, q.largest)
        .into_iter()
        .map(|at| {
            let Item { node, category } = items[at];
            json!({ "path": node.path.display().to_string(), "size": node.size,
                    "folder": node.folder, "category": category.as_str() })
        })
        .collect();
    let places = &m.places;
    json!({
        "measuredAt": m.at,
        "nextAt": m.at + EVERY,
        "tookMs": m.took_ms,
        "dataFolder": {
            "path": places.data_folder.display().to_string(),
            "from": places.source.as_str(),
            "found": m.found,
            "size": m.data_folder_size(),
            "change": data_change,
        },
        "logFolder": places.log_folder.as_ref().map(|p| p.display().to_string()),
        "changeSince": base.map(|b| b.at),
        "categories": categories,
        "workspaces": workspaces,
        "inWorkspaces": m.workspaces_size(),
        "volume": m.volume.as_ref().map(|v| json!({ "mount": v.mount, "total": v.total, "free": v.free })),
        "largestOver": over,
        "largest": listed,
        "unreadable": m.unreadable,
    })
}

/// The threshold of the largest items for `m` (see [`LARGEST_OVER`]).
pub fn largest_over(m: &Measurement) -> u64 {
    let all = m.data_folder_size() + m.workspaces_size();
    LARGEST_OVER.min(all / 100).max(crate::disk::ITEM_FLOOR)
}

fn part(p: Part) -> Value {
    json!({ "size": p.size, "items": p.items })
}

fn signed(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

#[cfg(test)]
#[path = "disk_report_tests.rs"]
mod tests;
