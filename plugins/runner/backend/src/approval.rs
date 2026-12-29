//! The approvals (wiki: Runner plugin, Approval): for each script, the SHA-256 of what it runs as
//! the person last wrote it in the tab or allowed it (in the tab or on the conversation's card),
//! or as an agent's `allow_script` allowed it once the workspace's approval level let the call
//! through ([`By::Agent`]), kept in the plugin's data folder (`${data}/approved.json`, never in
//! the workspace, so no clone or pull brings one).
//!
//! **The digest is the gate.** The core cannot tell an allowed command from another, so the
//! plugin starts a script only when the digest of what it is about to send equals the one
//! recorded ([`Approvals::state`]). It covers the name and exactly what the core gets: the
//! program, every argument, the folder and the environment, so two spellings of one command
//! (a line, or `{ program, args }`) are the same script and any change to what runs is another.
//!
//! Each record also keeps the script as it was approved, for **Allow** to show the old line next
//! to the new one, and the folder the scripts were in ([`folder_identity`]): the data folder is
//! the workspace's, so a workspace pointed at another clone or repository starts with nothing
//! allowed. A data file that cannot be read counts as no approval: every script then needs the
//! person's OK again, never the reverse. A record may also note the line the person declined on
//! the card ([`Approvals::decline`]): it allows nothing, and only tells agents not to ask again.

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
/// The key of a record noting that the person declined a line on the conversation's card
/// (`decline`): `{ digest, at }`. It allows nothing, and counts only while the script's digest
/// is that one. A file written before this key simply has none.
const DECLINED: &str = "declined";

/// How a script's approval was recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum By {
    /// The person saved it through the tab's form.
    Written,
    /// The person clicked **Allow** (in the tab, or on the conversation's `allow` card).
    Allowed,
    /// An agent's `allow_script`, which the workspace's approval level let through (a large
    /// tool: the person confirmed it, or a rule lets agents do it alone). The conversation that
    /// called it, when the call named it: for display only.
    Agent { conversation: Option<String>, title: Option<String> },
}

impl By {
    fn as_str(&self) -> &'static str {
        match self {
            By::Written => "written",
            By::Allowed => "allowed",
            By::Agent { .. } => "agent",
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
/// `[tag, name, argv, cwd, env]`, `cwd` `""` for the workspace, `env` sorted by name; a script
/// marked `worktree` adds `{ "worktree": true }` at the end, since it widens where the script
/// runs (any agent's own folder). A script without the mark keeps the digest it always had, so
/// what the person allowed before this field existed stays allowed; adding or removing the mark
/// needs their OK again.
pub fn digest(script: &Script) -> String {
    let mut canonical = json!([DOMAIN, script.name, script.argv, script.cwd.as_deref().unwrap_or(""), script.env]);
    if script.worktree
        && let Some(parts) = canonical.as_array_mut()
    {
        parts.push(json!({ "worktree": true }));
    }
    let bytes = Sha256::digest(canonical.to_string().as_bytes());
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// What tells the folder the scripts are in from another: a hash of the identity (volume and
/// file index, or device and inode) of the `files.write` pre-open `scripts_dir`, from
/// `wasi:filesystem`'s `metadata-hash`. `None` when the pre-open is not there or the host gives
/// no hash. The host hashes with its own build's hasher, so a Papote update may change it: every
/// script then needs the person's OK once more, never the reverse.
#[cfg(target_arch = "wasm32")]
pub fn folder_identity(scripts_dir: &str) -> Option<String> {
    let (dir, _) = wasip2::filesystem::preopens::get_directories().into_iter().find(|(_, name)| name == scripts_dir)?;
    match dir.metadata_hash() {
        Ok(h) => Some(format!("{:016x}{:016x}", h.upper, h.lower)),
        Err(e) => {
            eprintln!("runner: the scripts folder gives no identity, so approvals are not tied to it: {e:?}");
            None
        }
    }
}

/// The approvals, in the data folder, for the scripts of one folder.
pub struct Approvals {
    dir: PathBuf,
    /// The folder the scripts are in ([`folder_identity`]): a record counts only in the folder
    /// it was made in, since the data folder is the workspace's and the workspace may be pointed
    /// at another folder (another clone, another repository).
    folder: Option<String>,
    /// A test's count of the reads of the file.
    #[cfg(test)]
    pub reads: std::cell::Cell<usize>,
}

/// The records of `approved.json`, read once, for the folder of the [`Approvals`] that read them.
pub struct Records {
    records: Map<String, Value>,
    folder: Value,
}

impl Records {
    /// Whether `script`, whose digest is `digest`, may start.
    pub fn state(&self, script: &Script, digest: &str) -> State {
        match self.records.get(&script.key()) {
            Some(r) if r.get("folder").unwrap_or(&Value::Null) != &self.folder => State::NeedsOk { allowed: None },
            Some(r) if r.get("digest").and_then(Value::as_str) == Some(digest) => State::Allowed,
            Some(r) => State::NeedsOk { allowed: r.get("script").cloned() },
            None => State::NeedsOk { allowed: None },
        }
    }

    /// Who saved `script` as it is now (its digest `digest`), when an agent did: `{ by:
    /// "agent", conversation?, title?, at }`. `None` once the line changed since (a hand edit,
    /// a pull) or the person wrote or allowed it.
    pub fn saved_by(&self, script: &Script, digest: &str) -> Option<Value> {
        let saved = self.records.get(&script.key())?.get(SAVED)?;
        (saved.get("digest").and_then(Value::as_str) == Some(digest)).then(|| {
            let mut shown = saved.clone();
            if let Some(o) = shown.as_object_mut() {
                o.remove("digest");
            }
            shown
        })
    }

    /// Whether the person declined `script` as it is now (its digest `digest`), in this folder,
    /// and has not allowed or saved it since: agents are then told not to ask for it again.
    pub fn declined(&self, script: &Script, digest: &str) -> bool {
        self.records.get(&script.key()).is_some_and(|r| {
            r.get("folder").unwrap_or(&Value::Null) == &self.folder && r.get(DECLINED).and_then(|d| d.get("digest")).and_then(Value::as_str) == Some(digest)
        })
    }

    /// Who allowed `script` as it is now (its digest `digest`), when an agent's `allow_script`
    /// did: `{ by: "agent", conversation, title, at }`. `None` when it is not allowed as it is,
    /// or the person wrote or allowed it.
    pub fn allowed_by(&self, script: &Script, digest: &str) -> Option<Value> {
        if self.state(script, digest) != State::Allowed {
            return None;
        }
        let record = self.records.get(&script.key())?;
        (record.get("by").and_then(Value::as_str) == Some("agent")).then(|| {
            let agent = record.get("agent").cloned().unwrap_or(Value::Null);
            json!({ "by": "agent", "conversation": agent["conversation"], "title": agent["title"], "at": record.get("at") })
        })
    }
}

impl Approvals {
    pub fn new(dir: impl Into<PathBuf>) -> Approvals {
        Approvals {
            dir: dir.into(),
            folder: None,
            #[cfg(test)]
            reads: std::cell::Cell::new(0),
        }
    }

    /// The same approvals for the scripts of the folder `folder` ([`folder_identity`]).
    pub fn in_folder(mut self, folder: Option<String>) -> Approvals {
        self.folder = folder;
        self
    }

    /// The records, read once: for a listing of every script.
    pub fn records(&self) -> Records {
        Records { records: self.read(), folder: json!(self.folder) }
    }

    /// The records by name key: `{ digest, script, by, at }`. Empty when the file is missing
    /// or cannot be read (logged).
    fn read(&self) -> Map<String, Value> {
        #[cfg(test)]
        self.reads.set(self.reads.get() + 1);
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
        self.records().state(script, &digest(script))
    }

    /// Who saved `script` as it is now, when an agent did ([`Records::saved_by`]).
    pub fn saved_by(&self, script: &Script) -> Option<Value> {
        self.records().saved_by(script, &digest(script))
    }

    /// An agent saved `script` (`save_script`): **never an approval**. Whatever the person had
    /// approved under its name stops counting (its line kept for **Allow** to show the old one
    /// next to the new), so even the very line they allowed needs their OK again, and who saved
    /// it is noted for the tab: `conversation` and `title` when the tool call named them.
    ///
    /// Gives back the record it replaced, for [`Approvals::put_back`] when the file write that
    /// follows fails: the approval is taken back first, so a failure in between never leaves
    /// an agent's line allowed.
    pub fn saved_by_agent(&self, script: &Script, conversation: Option<&str>, title: Option<&str>, at: u64) -> Result<Option<Value>, String> {
        let mut records = self.read();
        let before = records.remove(&script.key());
        let mut record = Map::new();
        let here = json!(self.folder);
        // The line approved before, and a line the person declined: saving that very line again
        // must not make agents ask for it again.
        let kept = before.as_ref().filter(|r| r.get("folder").unwrap_or(&Value::Null) == &here);
        for key in ["script", DECLINED] {
            if let Some(v) = kept.and_then(|r| r.get(key)) {
                record.insert(key.into(), v.clone());
            }
        }
        record.insert("folder".into(), here);
        let saved = json!({ "digest": digest(script), "by": "agent", "conversation": conversation, "title": title, "at": at });
        record.insert(SAVED.into(), saved);
        records.insert(script.key(), Value::Object(record));
        self.write(records)?;
        Ok(before)
    }

    /// Puts back the record of the script named `name` as it was before (`None`: no record), when
    /// what replaced it did not happen.
    pub fn put_back(&self, name: &str, before: Option<Value>) -> Result<(), String> {
        let mut records = self.read();
        match before {
            Some(r) => records.insert(key_of(name), r),
            None => records.remove(&key_of(name)),
        };
        self.write(records)
    }

    /// Records `script` as approved, by the person or an agent ([`By::Agent`], its conversation
    /// kept under `agent`), at `at` (ms since the epoch). A note of an agent's save goes with the
    /// record it replaces.
    pub fn record(&self, script: &Script, by: By, at: u64) -> Result<(), String> {
        let mut records = self.read();
        let mut record = json!({ "digest": digest(script), "script": script.to_value(), "by": by.as_str(), "at": at, "folder": self.folder });
        if let By::Agent { conversation, title } = &by {
            record["agent"] = json!({ "conversation": conversation, "title": title });
        }
        records.insert(script.key(), record);
        self.write(records)
    }

    /// The person declined `script` as it is now, at `at`: noted beside what its record holds (a
    /// record of another folder is replaced). It allows nothing; [`Approvals::record`] (an Allow,
    /// a save in the tab) writes the record anew, which clears it.
    pub fn decline(&self, script: &Script, at: u64) -> Result<(), String> {
        let mut records = self.read();
        let here = json!(self.folder);
        let mut record = match records.remove(&script.key()) {
            Some(Value::Object(r)) if r.get("folder").unwrap_or(&Value::Null) == &here => r,
            _ => Map::new(),
        };
        record.insert("folder".into(), here);
        record.insert(DECLINED.into(), json!({ "digest": digest(script), "at": at }));
        records.insert(script.key(), Value::Object(record));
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
