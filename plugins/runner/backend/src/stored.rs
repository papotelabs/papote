//! The stored logs (wiki: Runner plugin, Logs and history, "Stored"): one file per run,
//! `${data}/logs/<run>.log`, that only the pump's timer appends to ([`crate::pump`]). The file is
//! the one copy every window reads from, each at its own place, so two windows on one run never
//! share a cursor.
//!
//! **The format: JSON lines**, one record each, in the order read. Each record is what the log
//! widget's `append` takes, plus `c`, the core's cursor after it (where a read of the core's ring
//! resumes when the plugin starts again):
//!
//! | Record | Meaning |
//! |---|---|
//! | `{ c, stream, ts, text }` | output as read from a pipe (a raw chunk, lines split by the widget) |
//! | `{ c, close: true }` | the open lines end (before a note, and at the run's end) |
//! | `{ c, lines: [{ text, stream: "system", ts }] }` | the plugin's own note: bytes not kept |
//! | `{ c, end: { state, exitCode?, endedAt? } }` | the run ended: the view draws a divider. Last |
//!
//! A place in the file is a byte offset at the start of a record; the pump's `run.log` events
//! and the `log` handler's pages carry them, so a view knows what it already has.

use serde_json::{Value, json};
use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;

/// The folder of the stored logs, in the data folder.
pub const DIR: &str = "logs";
/// What one page of the `log` handler reads at most, in bytes of the file.
pub const PAGE_BYTES: u64 = 192 * 1024;
/// What a view reads of a log at most, from its end: past it the start is left out and said so.
pub const SHOWN_BYTES: u64 = 4 * 1024 * 1024;
/// What the end of a file is read for its last record: more than any record holds.
const LAST_BYTES: u64 = 128 * 1024;

/// Whether `id` can name a file: a run id of the core (`x_` and letters or digits).
pub fn is_run_id(id: &str) -> bool {
    (3..=64).contains(&id.len()) && id.starts_with("x_") && id[2..].chars().all(|c| c.is_ascii_alphanumeric())
}

/// A record as a view takes it: without the core's cursor.
pub fn shown(record: &Value) -> Value {
    let mut r = record.clone();
    if let Some(o) = r.as_object_mut() {
        o.remove("c");
    }
    r
}

/// Where a run's stored log resumes: the core's cursor after its last record, its size, and
/// whether it holds the run's end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Resume {
    pub cursor: u64,
    pub size: u64,
    pub ended: bool,
}

/// One page of a stored log.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Where it starts: `from`, or past what was left out.
    pub from: u64,
    /// Where the next page starts.
    pub next: u64,
    /// The records, as a view takes them.
    pub records: Vec<Value>,
    /// The file's size when read.
    pub size: u64,
    /// The bytes before `from` left out, when the view asked from the start of a long log.
    pub skipped: u64,
}

/// The stored logs, in the data folder.
pub struct Logs {
    dir: PathBuf,
}

impl Logs {
    pub fn new(data: impl Into<PathBuf>) -> Logs {
        Logs { dir: data.into().join(DIR) }
    }

    fn path(&self, run: &str) -> PathBuf {
        self.dir.join(format!("{run}.log"))
    }

    /// The size of `run`'s file; 0 when it has none.
    pub fn size(&self, run: &str) -> u64 {
        std::fs::metadata(self.path(run)).map(|m| m.len()).unwrap_or(0)
    }

    /// Whether `run` has a file.
    pub fn exists(&self, run: &str) -> bool {
        self.path(run).is_file()
    }

    /// Appends `records` (each with its `c`) to `run`'s file: the offsets before and after.
    pub fn append(&self, run: &str, records: &[Value]) -> Result<(u64, u64), String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("could not make the logs folder: {e}"))?;
        let mut text = String::new();
        for r in records {
            text.push_str(&r.to_string());
            text.push('\n');
        }
        let mut f = OpenOptions::new().create(true).append(true).open(self.path(run)).map_err(|e| format!("could not open the log of {run}: {e}"))?;
        let at = f.seek(SeekFrom::End(0)).map_err(|e| e.to_string())?;
        f.write_all(text.as_bytes()).map_err(|e| format!("could not store the log of {run}: {e}"))?;
        Ok((at, at + text.len() as u64))
    }

    /// Removes `run`'s file; one already gone is not an error.
    pub fn remove(&self, run: &str) -> Result<(), String> {
        match std::fs::remove_file(self.path(run)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(format!("could not remove the log of {run}: {e}")),
            _ => Ok(()),
        }
    }

    /// The bytes of `run`'s file from `from`, at most `max`; `None` when it has no file.
    fn read_at(&self, run: &str, from: u64, max: u64) -> Result<Option<(Vec<u8>, u64)>, String> {
        let mut f = match File::open(self.path(run)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("could not read the log of {run}: {e}")),
        };
        let size = f.metadata().map_err(|e| e.to_string())?.len();
        let from = from.min(size);
        f.seek(SeekFrom::Start(from)).map_err(|e| e.to_string())?;
        let mut bytes = Vec::new();
        f.take(max).read_to_end(&mut bytes).map_err(|e| format!("could not read the log of {run}: {e}"))?;
        Ok(Some((bytes, size)))
    }

    /// The records from the end of `run`'s file, at most [`LAST_BYTES`] of it, oldest first, and
    /// whether the file holds more before them.
    pub fn last_records(&self, run: &str) -> Result<(Vec<Value>, bool), String> {
        let size = self.size(run);
        let from = size.saturating_sub(LAST_BYTES);
        let Some((bytes, _)) = self.read_at(run, from, LAST_BYTES)? else { return Ok((Vec::new(), false)) };
        let skip = if from == 0 { 0 } else { bytes.iter().position(|&b| b == b'\n').map_or(bytes.len(), |i| i + 1) };
        Ok((parse(&bytes[skip..]), from > 0))
    }

    /// Where `run`'s file resumes. A last line cut short (the plugin stopped while writing) is
    /// cut off, so the next record starts on a line of its own.
    pub fn resume(&self, run: &str) -> Result<Resume, String> {
        let size = self.size(run);
        if size == 0 {
            return Ok(Resume::default());
        }
        let from = size.saturating_sub(LAST_BYTES);
        let (bytes, _) = self.read_at(run, from, LAST_BYTES)?.unwrap_or_default();
        let whole = bytes.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
        if whole < bytes.len() {
            let f = OpenOptions::new().write(true).open(self.path(run)).map_err(|e| e.to_string())?;
            f.set_len(from + whole as u64).map_err(|e| format!("could not repair the log of {run}: {e}"))?;
        }
        // A window that starts inside the file starts inside a record: its first line is cut.
        let skip = if from == 0 { 0 } else { bytes.iter().position(|&b| b == b'\n').map_or(whole, |i| i + 1).min(whole) };
        let records = parse(&bytes[skip..whole]);
        let cursor = records.iter().rev().find_map(|r| r["c"].as_u64()).unwrap_or(0);
        let ended = records.last().is_some_and(|r| r.get("end").is_some());
        Ok(Resume { cursor, size: from + whole as u64, ended })
    }

    /// A page of `run`'s file from `from` (the start of a record), or `None` when it has no
    /// file. With `from` absent, a log longer than [`SHOWN_BYTES`] starts at the first record
    /// within its last [`SHOWN_BYTES`].
    pub fn page(&self, run: &str, from: Option<u64>) -> Result<Option<Page>, String> {
        let size = if self.exists(run) { self.size(run) } else { return Ok(None) };
        let (start, skipped) = match from {
            Some(f) => (f, 0),
            None if size > SHOWN_BYTES => {
                let cut = size - SHOWN_BYTES;
                let (bytes, _) = self.read_at(run, cut, PAGE_BYTES)?.unwrap_or_default();
                let at = cut + bytes.iter().position(|&b| b == b'\n').map_or(bytes.len(), |i| i + 1) as u64;
                (at, at)
            }
            None => (0, 0),
        };
        if start > 0 && start < size {
            let (before, _) = self.read_at(run, start - 1, 1)?.unwrap_or_default();
            if before != b"\n" {
                return Err(format!("{start} is not the start of a record of the log of {run}"));
            }
        }
        let (bytes, size) = self.read_at(run, start, PAGE_BYTES)?.unwrap_or_default();
        // Whole records only; one longer than a page (none is written) is read whole.
        let whole = match bytes.iter().rposition(|&b| b == b'\n') {
            Some(i) => i + 1,
            None if bytes.is_empty() => 0,
            None => {
                let (more, _) = self.read_at(run, start, size - start)?.unwrap_or_default();
                return Ok(Some(page_of(start, &more, size, skipped)));
            }
        };
        Ok(Some(page_of(start, &bytes[..whole], size, skipped)))
    }
}

fn page_of(from: u64, bytes: &[u8], size: u64, skipped: u64) -> Page {
    Page { from, next: from + bytes.len() as u64, records: parse(bytes).iter().map(shown).collect(), size, skipped }
}

/// The records of whole JSON lines; a line that is not one is skipped (logged).
fn parse(bytes: &[u8]) -> Vec<Value> {
    String::from_utf8_lossy(bytes)
        .lines()
        .filter(|l| !l.is_empty())
        .filter_map(|l| match serde_json::from_str::<Value>(l) {
            Ok(v) if v.is_object() => Some(v),
            _ => {
                eprintln!("runner: a line of a stored log is not a record; skipped");
                None
            }
        })
        .collect()
}

/// The end record of a run whose final record is `run`: its `state`, and its `exitCode`,
/// `endedAt` and `stoppedBy` (Papote stopped it: `worktree-end`) when it has them.
pub fn end_record(cursor: u64, run: &Value) -> Value {
    let mut end = json!({ "state": run["state"] });
    for key in ["exitCode", "endedAt", "stoppedBy"] {
        if !run[key].is_null() {
            end[key] = run[key].clone();
        }
    }
    json!({ "c": cursor, "end": end })
}

#[cfg(test)]
#[path = "stored_tests.rs"]
mod tests;
