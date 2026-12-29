//! `.papote/runner/runner.json` in the workspace folder (wiki: Runner plugin, Scripts), which the
//! grant `files.write: ["${workspace}/.papote/runner"]` pre-opens as `/workspace/.papote/runner`.
//!
//! - **Read** at every request, never cached: a `git pull` or a hand edit changes it under the
//!   plugin. Each entry is checked on its own ([`Entry`]), so one bad script does not hide the
//!   others; two scripts whose names are the same ignoring case are both refused.
//! - **Written** by a temporary file renamed over it, one writer at a time (the backend serves one
//!   message at a time). Entries the plugin cannot read are written back as they were. A file
//!   that cannot be read whole (not JSON, a newer format) is never written over.
//! - Its version is a hash of its bytes ([`version_of`]), so a writer that read version `v` can
//!   refuse to write over a file that changed since.

use crate::script::{Script, key_of};
use papote_plugin_sdk::version_of;
use papote_plugin_support::stored_file::{self, Content};
use serde_json::{Map, Value, json};
use std::collections::HashMap;
use std::path::PathBuf;

/// The file's name, in its folder.
pub const FILE: &str = "runner.json";
/// The file as the person knows it, for messages.
pub const SHOWN: &str = ".papote/runner/runner.json";
/// The format this plugin reads and writes.
pub const FORMAT: u64 = 1;
/// The file is read up to this size.
pub const MAX_FILE: u64 = stored_file::MAX_FILE;
/// The most scripts a file may hold.
pub const MAX_SCRIPTS: usize = 500;
/// The version of a missing file.
pub const NO_FILE: &str = "";

/// One entry of `scripts`: as written, and checked.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub raw: Value,
    pub script: Result<Script, String>,
}

/// What the file holds.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Scripts {
    pub entries: Vec<Entry>,
}

impl Scripts {
    /// The valid script named `name`, ignoring case.
    pub fn find(&self, name: &str) -> Option<&Script> {
        self.index_of(name).and_then(|i| self.entries[i].script.as_ref().ok())
    }

    /// The entry named `name` ignoring case, valid or not.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        let key = key_of(name);
        self.entries.iter().position(|e| entry_name(&e.raw).is_some_and(|n| key_of(n) == key))
    }
}

/// An entry's name as written, if it has one in text.
pub fn entry_name(raw: &Value) -> Option<&str> {
    raw.get("name").and_then(Value::as_str)
}

/// What reading the file found.
#[derive(Debug, Clone, PartialEq)]
pub enum Loaded {
    /// No file yet: no scripts.
    Missing,
    Read {
        scripts: Scripts,
        version: String,
    },
    /// It cannot be used: why, for the person ("it is not valid JSON (…)").
    Unreadable {
        reason: String,
        version: String,
    },
}

impl Loaded {
    pub fn version(&self) -> &str {
        match self {
            Loaded::Missing => NO_FILE,
            Loaded::Read { version, .. } | Loaded::Unreadable { version, .. } => version,
        }
    }
}

/// Reads the text of a file: its scripts, or why it cannot be used.
pub fn parse(text: &str) -> Result<Scripts, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("it is not valid JSON ({e})"))?;
    let Some(o) = v.as_object() else { return Err("it is not a JSON object { version, scripts }".into()) };
    if let Some(k) = o.keys().find(|k| !["$schema", "version", "scripts"].contains(&k.as_str())) {
        return Err(format!("it has an unknown field {k:?}"));
    }
    match o.get("version").and_then(Value::as_u64) {
        Some(FORMAT) => {}
        Some(n) if n > FORMAT => return Err(format!("it was written by a newer version of the Runner plugin (format {n})")),
        _ => return Err(format!("its version must be {FORMAT}")),
    }
    let list = match o.get("scripts") {
        None => return Ok(Scripts::default()),
        Some(Value::Array(a)) => a,
        Some(_) => return Err("its scripts must be a list".into()),
    };
    if list.len() > MAX_SCRIPTS {
        return Err(format!("it holds more than {MAX_SCRIPTS} scripts"));
    }
    let mut entries: Vec<Entry> = list.iter().map(|raw| Entry { raw: raw.clone(), script: Script::from_value(raw) }).collect();
    let mut seen: HashMap<String, usize> = HashMap::new();
    for e in &entries {
        if let Some(name) = entry_name(&e.raw) {
            *seen.entry(key_of(name)).or_default() += 1;
        }
    }
    for e in &mut entries {
        if let Some(name) = entry_name(&e.raw)
            && seen[&key_of(name)] > 1
        {
            e.script = Err(format!("two scripts are named {name} (ignoring case): rename one"));
        }
    }
    Ok(Scripts { entries })
}

/// The file's text for `scripts`, two-space indented, ending with a line break.
pub fn to_text(scripts: &Scripts) -> String {
    let list: Vec<Value> = scripts.entries.iter().map(|e| e.raw.clone()).collect();
    let mut o = Map::new();
    o.insert("version".into(), json!(FORMAT));
    o.insert("scripts".into(), Value::Array(list));
    let mut text = serde_json::to_string_pretty(&Value::Object(o)).unwrap_or_default();
    text.push('\n');
    text
}

/// The folder the file is in.
pub struct Store {
    dir: PathBuf,
    /// A test's switch: every write fails, as a full disk or a locked file would.
    #[cfg(test)]
    pub fail_saves: bool,
}

impl Store {
    pub fn new(dir: impl Into<PathBuf>) -> Store {
        Store {
            dir: dir.into(),
            #[cfg(test)]
            fail_saves: false,
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.join(FILE)
    }

    /// Reads the file. An I/O failure other than a missing file is an error.
    pub fn load(&self) -> Result<Loaded, String> {
        let (text, version) = match stored_file::read_text(&self.path(), SHOWN)? {
            Content::Missing => return Ok(Loaded::Missing),
            Content::Unreadable { reason, version } => return Ok(Loaded::Unreadable { reason, version }),
            Content::Text { text, version } => (text, version),
        };
        Ok(match parse(&text) {
            Ok(scripts) => Loaded::Read { scripts, version },
            Err(reason) => Loaded::Unreadable { reason, version },
        })
    }

    /// Writes `scripts` by a temporary file renamed over the file; answers the new version.
    pub fn save(&self, scripts: &Scripts) -> Result<String, String> {
        #[cfg(test)]
        if self.fail_saves {
            return Err(format!("could not write {SHOWN}: the disk is full"));
        }
        let text = to_text(scripts);
        write_atomic(&self.dir, FILE, text.as_bytes()).map_err(|e| format!("could not write {SHOWN}: {e}"))?;
        Ok(version_of(text.as_bytes()))
    }
}

/// Writes `bytes` to `dir/name` through a temporary file renamed over it, creating `dir` if
/// needed (see [`stored_file::replace`]).
pub fn write_atomic(dir: &std::path::Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    stored_file::replace(dir, name, bytes)
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
