//! Who wrote the uncommitted lines (wiki: Git plugin › Ask about these lines): each `edit` or
//! `write` an agent makes on disk records `{ conversation, path, lines }`, so that the Git
//! plugin's `owners` handler can answer which conversation last wrote a line that no commit
//! holds yet (a commit's `Papote-Conversation:` trailer takes over once it is made).
//!
//! **Where.** One small file in the repository's own folder, `.git/papote-line-owners.json`: both
//! plugins reach the workspace folder and neither the other's data folder, git never tracks what
//! is in `.git`, and a worktree's records live under its folder's name beside the main checkout's.
//! Files writes it (here); Git reads it, and drops the entry of a file that has no uncommitted
//! change any more (`plugins/git/backend/src/owners.rs`). A workspace that is not the top of a
//! repository records nothing.
//!
//! **Format.** `{ "version": 1, "folders": { "<folder>": { "<path>": [{ "c", "s", "e", "at" }] } } }`:
//! `folder` is [`crate::workspace::Workspace::folder`] (empty for the workspace folder), `c` the
//! conversation, `s` to `e` the lines (from 1, both ends in), `at` seconds since 1970.
//!
//! **Bounds.** At most [`MAX_RANGES`] ranges per file and [`MAX_FILES`] files; a range older than
//! [`KEEP_SECS`] goes. A record is only a hint: the Git plugin counts it for lines git says are
//! uncommitted, so a change made outside Papote's tools can only make it miss, never invent a
//! committed line's author.

use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The key of a tool call's conversation in `_meta`.
pub const CONVERSATION: &str = "papote/conversation";
/// The record's name inside the repository's `.git` folder.
pub const FILE_NAME: &str = "papote-line-owners.json";
/// Most files kept; the ones written longest ago go first.
pub const MAX_FILES: usize = 200;
/// Most ranges kept for one file; the oldest go first.
pub const MAX_RANGES: usize = 64;
/// A range is dropped this long after it was written, in seconds (30 days).
pub const KEEP_SECS: u64 = 30 * 24 * 60 * 60;

/// The conversation id of a call's `_meta`, when it is one an address can carry as it is.
pub fn conversation_of(meta: &Value) -> Option<&str> {
    let id = meta[CONVERSATION]["id"].as_str()?;
    let ok = !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then_some(id)
}

/// Seconds since 1970 by the system clock; 0 when it is before.
pub fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Lines `start` to `end` (from 1, both in) of a file, last written by `conversation` at `at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owned {
    pub conversation: String,
    pub start: u32,
    pub end: u32,
    pub at: u64,
}

/// One change of lines: `removed` lines from line `start` became `added` lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hunk {
    pub start: u32,
    pub removed: u32,
    pub added: u32,
}

/// The one hunk that turns `before` into `after`: the lines they share at the top and at the
/// bottom are left out. None when they are the same, or have more lines than a `u32` counts.
pub fn hunk_of(before: &str, after: &str) -> Option<Hunk> {
    let a: Vec<&str> = before.split_inclusive('\n').collect();
    let b: Vec<&str> = after.split_inclusive('\n').collect();
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let (removed, added) = (a.len() - head - tail, b.len() - head - tail);
    if removed == 0 && added == 0 {
        return None;
    }
    Some(Hunk {
        start: u32::try_from(head + 1).ok()?,
        removed: u32::try_from(removed).ok()?,
        added: u32::try_from(added).ok()?,
    })
}

/// Applies `hunk`, made by `conversation` at `at`, to the ranges of one file: lines above it stay,
/// lines below move by what it added or removed, lines it removed lose their range (cut in two
/// when it fell inside one), and the lines it added belong to `conversation`.
pub fn apply(ranges: &mut Vec<Owned>, hunk: Hunk, conversation: &str, at: u64) {
    let below = hunk.start.saturating_add(hunk.removed);
    let shift = |line: u32| u32::try_from((i64::from(line) + i64::from(hunk.added) - i64::from(hunk.removed)).max(1)).unwrap_or(u32::MAX);
    let mut next: Vec<Owned> = Vec::with_capacity(ranges.len() + 2);
    for r in ranges.drain(..) {
        if r.start < hunk.start {
            next.push(Owned {
                end: r.end.min(hunk.start - 1),
                ..r.clone()
            });
        }
        if r.end >= below {
            next.push(Owned {
                start: shift(r.start.max(below)),
                end: shift(r.end),
                ..r
            });
        }
    }
    if hunk.added > 0 {
        next.push(Owned {
            conversation: conversation.to_owned(),
            start: hunk.start,
            end: hunk.start.saturating_add(hunk.added - 1),
            at,
        });
    }
    next.sort_by_key(|r| r.start);
    // Neighbours of one conversation are one range.
    let mut merged: Vec<Owned> = Vec::with_capacity(next.len());
    for r in next {
        match merged.last_mut() {
            Some(last) if last.conversation == r.conversation && last.end.saturating_add(1) >= r.start => {
                last.end = last.end.max(r.end);
                last.at = last.at.max(r.at);
            }
            _ => merged.push(r),
        }
    }
    while merged.len() > MAX_RANGES {
        if let Some(oldest) = merged.iter().enumerate().min_by_key(|(_, r)| r.at).map(|(i, _)| i) {
            merged.remove(oldest);
        }
    }
    *ranges = merged;
}

fn ranges_of(value: &Value) -> Vec<Owned> {
    let Some(list) = value.as_array() else { return Vec::new() };
    list.iter()
        .filter_map(|r| {
            let n = |k: &str| r[k].as_u64();
            Some(Owned {
                conversation: r["c"].as_str()?.to_owned(),
                start: u32::try_from(n("s")?).ok()?,
                end: u32::try_from(n("e")?).ok()?,
                at: n("at").unwrap_or(0),
            })
        })
        .filter(|r| r.start >= 1 && r.start <= r.end)
        .collect()
}

fn ranges_json(ranges: &[Owned]) -> Value {
    Value::Array(
        ranges
            .iter()
            .map(|r| json!({ "c": r.conversation, "s": r.start, "e": r.end, "at": r.at }))
            .collect(),
    )
}

/// The record file of a repository.
pub struct Store {
    path: PathBuf,
}

impl Store {
    /// The record of the repository whose top is `root`; None when `root/.git` is not a folder (no
    /// repository, or a linked worktree's file), where nothing is recorded.
    pub fn open(root: &Path) -> Option<Store> {
        let git = root.join(".git");
        std::fs::symlink_metadata(&git)
            .ok()
            .filter(|m| m.is_dir())
            .map(|_| Store { path: git.join(FILE_NAME) })
    }

    /// What is kept: a missing or unreadable file is an empty record.
    fn load(&self) -> Value {
        let parsed = std::fs::read(&self.path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        match parsed {
            Some(v) if v["folders"].is_object() => v,
            _ => json!({ "version": 1, "folders": {} }),
        }
    }

    fn save(&self, record: &Value) -> Result<(), String> {
        let bytes = serde_json::to_vec(record).map_err(|e| e.to_string())?;
        crate::workspace::write_atomic(&self.path, &bytes).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Records that `conversation` made `hunk` in `path` of the root `folder` at `now`, moving what
    /// was recorded for the file, then drops what is old or beyond the bounds.
    pub fn record(&self, folder: &str, path: &str, hunk: Hunk, conversation: &str, now: u64) -> Result<(), String> {
        let mut record = self.load();
        let mut ranges = ranges_of(&record["folders"][folder][path]);
        apply(&mut ranges, hunk, conversation, now);
        record["folders"][folder][path] = ranges_json(&ranges);
        prune(&mut record, now);
        self.save(&record)
    }

    /// Forgets `path` of `folder`: it is deleted. Best effort.
    pub fn forget(&self, folder: &str, path: &str) {
        let mut record = self.load();
        let Some(files) = record["folders"][folder].as_object_mut() else { return };
        if files.remove(path).is_some() {
            prune(&mut record, now_secs());
            if let Err(why) = self.save(&record) {
                eprintln!("files: the line owners were not saved: {why}");
            }
        }
    }
}

/// Drops the ranges older than [`KEEP_SECS`], the files and folders left empty, and the files
/// written longest ago beyond [`MAX_FILES`].
pub fn prune(record: &mut Value, now: u64) {
    let mut files: Vec<(u64, String, String)> = Vec::new();
    if let Some(folders) = record["folders"].as_object_mut() {
        for (folder, entries) in folders.iter_mut() {
            let Some(entries) = entries.as_object_mut() else { continue };
            for (path, list) in entries.iter_mut() {
                let kept: Vec<Owned> = ranges_of(list).into_iter().filter(|r| now.saturating_sub(r.at) <= KEEP_SECS).collect();
                files.push((kept.iter().map(|r| r.at).max().unwrap_or(0), folder.clone(), path.clone()));
                *list = ranges_json(&kept);
            }
            entries.retain(|_, list| list.as_array().is_some_and(|l| !l.is_empty()));
        }
        folders.retain(|_, entries| entries.as_object().is_some_and(|e| !e.is_empty()));
    }
    files.retain(|(_, folder, path)| !record["folders"][folder.as_str()][path.as_str()].is_null());
    if files.len() > MAX_FILES {
        files.sort();
        for (_, folder, path) in files.drain(..files.len() - MAX_FILES) {
            if let Some(entries) = record["folders"][folder.as_str()].as_object_mut() {
                entries.remove(&path);
            }
        }
        if let Some(folders) = record["folders"].as_object_mut() {
            folders.retain(|_, entries| entries.as_object().is_some_and(|e| !e.is_empty()));
        }
    }
}
