//! The QA files in the workspace, under `.papote/qa/`:
//!
//! - `findings.json`: `{ "version": 1, "findings": [Finding] }`
//! - `ignored.json`: `{ "version": 1, "ignored": [{ fingerprint, title, kind, reason, ignoredAt }] }`
//! - `runs/<runId>/run.json`: one Run.
//! - `scenarios/<id>.md`: one scenario ([`crate::scenario`]; its reads and writes are in
//!   [`crate::scenario_store`]).
//!
//! Every path is fixed, or made of a run id or a scenario id this module checked
//! ([`check_run_id`], [`crate::scenario::check_id`]). A file is
//! written whole beside itself and renamed over, so no reader sees half a file. A file this
//! plugin cannot read (not JSON, a newer `version`, an entry out of shape) is never written over:
//! the change is refused with the file and what is wrong.

use crate::model::{FINDING_STATES, RUN_STATES, check_run_id, check_stored, str_of};
use serde_json::{Value, json};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

/// The files' format; a file with a greater one was written by a newer plugin.
pub const FILE_VERSION: u64 = 1;
/// Where the folder is, for messages: relative to the workspace folder.
pub const SHOWN_DIR: &str = ".papote/qa";
const FINDINGS: &str = "findings.json";
const IGNORED: &str = "ignored.json";
const RUN: &str = "run.json";

/// The QA folder (`/workspace/.papote/qa` in the component), or a worktree's, for its scenarios
/// only ([`crate::worktree`]).
pub struct Store {
    pub(crate) dir: PathBuf,
    /// The folder as messages name it, relative to the workspace folder: [`SHOWN_DIR`], or
    /// `.papote/work/<name>/.papote/qa` for a worktree's.
    pub(crate) shown_dir: String,
}

pub(crate) fn shown(parts: &[&str]) -> String {
    format!("{SHOWN_DIR}/{}", parts.join("/"))
}

/// Writes `text` to `path` through a temporary file beside it, then renames it over.
pub fn write_atomic(path: &Path, shown: &str, text: &str) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("Could not write {shown}: {e}.");
    let folder = path
        .parent()
        .ok_or_else(|| format!("{shown} has no folder."))?;
    fs::create_dir_all(folder).map_err(fail)?;
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
    let temporary = folder.join(format!("{name}.tmp"));
    fs::write(&temporary, text).map_err(fail)?;
    fs::rename(&temporary, path).map_err(fail)
}

fn pretty(value: &Value) -> String {
    let mut text = serde_json::to_string_pretty(value).unwrap_or_default();
    text.push('\n');
    text
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store::shown_as(dir, SHOWN_DIR)
    }

    /// The QA folder `dir`, which messages name `shown_dir`.
    pub fn shown_as(dir: impl Into<PathBuf>, shown_dir: impl Into<String>) -> Store {
        Store {
            dir: dir.into(),
            shown_dir: shown_dir.into(),
        }
    }

    /// `parts` under this folder, as messages name it.
    pub(crate) fn shown(&self, parts: &[&str]) -> String {
        format!("{}/{}", self.shown_dir, parts.join("/"))
    }

    /// The text of `path`; `None` while it does not exist.
    pub(crate) fn read(path: &Path, shown: &str) -> Result<Option<String>, String> {
        match fs::read_to_string(path) {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("Could not read {shown}: {e}.")),
        }
    }

    /// The object `{ version, <key>: [..] }` of `path`, checked, and its list.
    fn read_list(
        &self,
        file: &str,
        key: &str,
        strings: &[&str],
        states: &[&str],
    ) -> Result<Vec<Value>, String> {
        let shown = shown(&[file]);
        let Some(text) = Self::read(&self.dir.join(file), &shown)? else {
            return Ok(Vec::new());
        };
        let value: Value =
            serde_json::from_str(&text).map_err(|e| format!("{shown} is not valid JSON: {e}."))?;
        match value.get("version").and_then(Value::as_u64) {
            Some(FILE_VERSION) => {}
            Some(v) if v > FILE_VERSION => {
                return Err(format!(
                    "{shown} is of version {v}, written by a newer QA plugin: update the plugin to read it."
                ));
            }
            _ => return Err(format!("{shown} has no \"version\": {FILE_VERSION}.")),
        }
        let list = value
            .get(key)
            .and_then(Value::as_array)
            .ok_or_else(|| format!("{shown} has no \"{key}\" list."))?;
        for (i, entry) in list.iter().enumerate() {
            check_stored(entry, &shown, &format!("entry {}", i + 1), strings, states)?;
        }
        Ok(list.clone())
    }

    fn write_list(&self, file: &str, key: &str, list: &[Value]) -> Result<(), String> {
        let text = pretty(&json!({ "version": FILE_VERSION, key: list }));
        write_atomic(&self.dir.join(file), &shown(&[file]), &text)
    }

    /// Every finding, oldest first; none while the file does not exist.
    pub fn findings(&self) -> Result<Vec<Value>, String> {
        let strings = ["id", "runId", "title", "kind", "fingerprint"];
        self.read_list(FINDINGS, "findings", &strings, &FINDING_STATES)
    }

    pub fn save_findings(&self, findings: &[Value]) -> Result<(), String> {
        self.write_list(FINDINGS, "findings", findings)
    }

    /// The ignored findings' entries; none while the file does not exist.
    pub fn ignored(&self) -> Result<Vec<Value>, String> {
        self.read_list(IGNORED, "ignored", &["fingerprint"], &[])
    }

    pub fn save_ignored(&self, ignored: &[Value]) -> Result<(), String> {
        self.write_list(IGNORED, "ignored", ignored)
    }

    fn run_file(&self, id: &str) -> Result<(PathBuf, String), String> {
        check_run_id(id)?;
        Ok((
            self.dir.join("runs").join(id).join(RUN),
            shown(&["runs", id, RUN]),
        ))
    }

    fn parse_run(text: &str, shown: &str) -> Result<Value, String> {
        let run: Value =
            serde_json::from_str(text).map_err(|e| format!("{shown} is not valid JSON: {e}."))?;
        check_stored(&run, shown, "the run", &["id"], &RUN_STATES)?;
        if run.get("startedAt").and_then(Value::as_u64).is_none() {
            return Err(format!("{shown}: the run has no startedAt."));
        }
        Ok(run)
    }

    /// The run `id`.
    pub fn run(&self, id: &str) -> Result<Value, String> {
        let (path, shown) = self.run_file(id)?;
        let text = Self::read(&path, &shown)?
            .ok_or_else(|| format!("{shown} does not exist: no run has the id {id}."))?;
        Self::parse_run(&text, &shown)
    }

    pub fn save_run(&self, run: &Value) -> Result<(), String> {
        let (path, shown) = self.run_file(str_of(run, "id"))?;
        write_atomic(&path, &shown, &pretty(run))
    }

    /// Every run, newest first. A run folder with no `run.json` (a crash, or a hand's work) is
    /// skipped; one that cannot be read is an error naming its file.
    pub fn runs(&self) -> Result<Vec<Value>, String> {
        let folder = self.dir.join("runs");
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(format!("Could not read {}: {e}.", shown(&["runs"]))),
        };
        let mut runs = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if check_run_id(&name).is_err() {
                continue;
            }
            let (path, shown) = self.run_file(&name)?;
            if let Some(text) = Self::read(&path, &shown)? {
                runs.push(Self::parse_run(&text, &shown)?);
            }
        }
        runs.sort_by(|a, b| {
            let key = |r: &Value| (r["startedAt"].as_u64(), str_of(r, "id").to_owned());
            key(b).cmp(&key(a))
        });
        Ok(runs)
    }

    /// The size of the file `path` (relative to the QA folder, checked by the caller), and its
    /// bytes read only when `fits` accepts the size. `None` when the file does not exist.
    pub fn read_file(
        &self,
        path: &str,
        fits: impl FnOnce(u64) -> Result<(), String>,
    ) -> Result<Option<Vec<u8>>, String> {
        let (file, shown) = (self.dir.join(path), shown(&[path]));
        let fail = |e: std::io::Error| format!("Could not read {shown}: {e}.");
        let size = match fs::metadata(&file) {
            Ok(meta) if meta.is_file() => meta.len(),
            Ok(_) => return Ok(None),
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(fail(e)),
        };
        fits(size)?;
        fs::read(&file).map(Some).map_err(fail)
    }

    /// Deletes the folder of run `id`, with its evidence.
    pub fn remove_run(&self, id: &str) -> Result<(), String> {
        check_run_id(id)?;
        let folder = self.dir.join("runs").join(id);
        match fs::remove_dir_all(&folder) {
            Err(e) if e.kind() != ErrorKind::NotFound => {
                Err(format!("Could not delete {}: {e}.", shown(&["runs", id])))
            }
            _ => Ok(()),
        }
    }
}

#[cfg(test)]
#[path = "store_tests.rs"]
mod tests;
