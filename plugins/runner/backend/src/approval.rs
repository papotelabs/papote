//! The person's approvals (wiki: Runner plugin, Approval): for each script, the SHA-256 of what
//! it runs as the person last wrote it in the tab or allowed it, kept in the plugin's data folder
//! (`${data}/approved.json`, never in the workspace, so no clone or pull brings one).
//!
//! **The digest is the gate.** The core cannot tell an allowed command from another, so the
//! plugin starts a script only when the digest of what it is about to send equals the one
//! recorded ([`Approvals::state`]). It covers the name and exactly what the core gets: the
//! program, every argument, the folder and the environment, so two spellings of one command
//! (a line, or `{ program, args }`) are the same script and any change to what runs is another.
//!
//! Each record also keeps the script as it was approved, for **Allow** to show the old line next
//! to the new one. A data file that cannot be read counts as no approval: every script then
//! needs the person's OK again, never the reverse.

use crate::file::write_atomic;
use crate::script::{Script, key_of};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::io::ErrorKind;
use std::path::PathBuf;

/// The file's name in the data folder.
pub const FILE: &str = "approved.json";
/// Its format.
const FORMAT: u64 = 1;
/// A tag that keeps this digest apart from any other SHA-256 of the same bytes.
const DOMAIN: &str = "papote.runner.script/1";
/// The key of a record noting an agent's save (`saved_by_agent`); such a record has no
/// `digest`, so it allows nothing.
const SAVED: &str = "savedByAgent";

/// How a script's approval was recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum By {
    /// The person saved it through the tab's form.
    Written,
    /// The person clicked **Allow**.
    Allowed,
}

impl By {
    fn as_str(self) -> &'static str {
        match self {
            By::Written => "written",
            By::Allowed => "allowed",
        }
    }
}

/// Whether a script may start.
#[derive(Debug, Clone, PartialEq)]
pub enum State {
    /// Its digest is the one recorded.
    Allowed,
    /// **Needs your OK**: no record for its name (`allowed` none), or one for another line
    /// (`allowed` the script as it was approved, `{ name, command, cwd?, env? }`).
    NeedsOk { allowed: Option<Value> },
}

/// The SHA-256 of what `script` runs, as 64 lowercase hex digits: the JSON array
/// `[tag, name, argv, cwd, env]`, `cwd` `""` for the workspace, `env` sorted by name.
pub fn digest(script: &Script) -> String {
    let canonical = json!([DOMAIN, script.name, script.argv, script.cwd.as_deref().unwrap_or(""), script.env]);
    let bytes = Sha256::digest(canonical.to_string().as_bytes());
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The approvals, in the data folder.
pub struct Approvals {
    dir: PathBuf,
}

impl Approvals {
    pub fn new(dir: impl Into<PathBuf>) -> Approvals {
        Approvals { dir: dir.into() }
    }

    /// The records by name key: `{ digest, script, by, at }`. Empty when the file is missing
    /// or cannot be read (logged).
    fn read(&self) -> Map<String, Value> {
        let text = match std::fs::read_to_string(self.dir.join(FILE)) {
            Ok(t) => t,
            Err(e) if e.kind() == ErrorKind::NotFound => return Map::new(),
            Err(e) => {
                eprintln!("runner: could not read {FILE}, every script needs the person's OK: {e}");
                return Map::new();
            }
        };
        let v: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
        match (v.get("version").and_then(Value::as_u64), v.get("scripts")) {
            (Some(FORMAT), Some(Value::Object(m))) => m.clone(),
            _ => {
                eprintln!("runner: {FILE} is not a format this version reads; every script needs the person's OK");
                Map::new()
            }
        }
    }

    fn write(&self, records: Map<String, Value>) -> Result<(), String> {
        let text = serde_json::to_string_pretty(&json!({ "version": FORMAT, "scripts": records })).unwrap_or_default();
        write_atomic(&self.dir, FILE, text.as_bytes()).map_err(|e| format!("could not record the approval: {e}"))
    }

    /// Whether `script` may start.
    pub fn state(&self, script: &Script) -> State {
        let records = self.read();
        match records.get(&script.key()) {
            Some(r) if r.get("digest").and_then(Value::as_str) == Some(&digest(script)) => State::Allowed,
            Some(r) => State::NeedsOk { allowed: r.get("script").cloned() },
            None => State::NeedsOk { allowed: None },
        }
    }

    /// Who saved `script` as it is now, when an agent did: `{ by: "agent", conversation?,
    /// title?, at }`. `None` once the line changed since (a hand edit, a pull) or the person
    /// wrote or allowed it.
    pub fn saved_by(&self, script: &Script) -> Option<Value> {
        let records = self.read();
        let saved = records.get(&script.key())?.get(SAVED)?;
        (saved.get("digest").and_then(Value::as_str) == Some(&digest(script))).then(|| {
            let mut shown = saved.clone();
            if let Some(o) = shown.as_object_mut() {
                o.remove("digest");
            }
            shown
        })
    }

    /// An agent saved `script` (`save_script`): **never an approval**. Whatever the person had
    /// approved under its name stops counting (its line kept for **Allow** to show the old one
    /// next to the new), so even the very line they allowed needs their OK again, and who saved
    /// it is noted for the tab: `conversation` and `title` when the tool call named them.
    pub fn saved_by_agent(&self, script: &Script, conversation: Option<&str>, title: Option<&str>, at: u64) -> Result<(), String> {
        let mut records = self.read();
        let before = records.remove(&script.key());
        let mut record = Map::new();
        if let Some(approved) = before.as_ref().and_then(|r| r.get("script")) {
            record.insert("script".into(), approved.clone());
        }
        let saved = json!({ "digest": digest(script), "by": "agent", "conversation": conversation, "title": title, "at": at });
        record.insert(SAVED.into(), saved);
        records.insert(script.key(), Value::Object(record));
        self.write(records)
    }

    /// Records `script` as approved by the person, at `at` (ms since the epoch). A note of an
    /// agent's save goes with the record it replaces.
    pub fn record(&self, script: &Script, by: By, at: u64) -> Result<(), String> {
        let mut records = self.read();
        records.insert(script.key(), json!({ "digest": digest(script), "script": script.to_value(), "by": by.as_str(), "at": at }));
        self.write(records)
    }

    /// Forgets the approval of the script named `name` (ignoring case), if any.
    pub fn forget(&self, name: &str) -> Result<(), String> {
        let mut records = self.read();
        if records.remove(&key_of(name)).is_some() { self.write(records) } else { Ok(()) }
    }
}

#[cfg(test)]
#[path = "approval_tests.rs"]
mod tests;
