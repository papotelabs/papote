//! The automated notes' outputs (wiki: Automated notes › Where the output is kept):
//! `.papote/dashboard/local/<panel id>.json` (a capital written `^` and its small letter, so
//! ids differing in case never share a file), one file per automated note, on this computer only:
//! `{ version: 1, text, run, writtenAt }`. `run` is the run that wrote it, or `null` for a
//! hand-written text moved here when the note was made automated.
//!
//! - **Ignored by git:** `local/.gitignore` ends with `*`, written when the folder is made and
//!   made so again before each write (written when missing, `*` added when it lacks it).
//! - **Written** by this backend alone, pretty-printed, through a temporary file and a rename;
//!   never a text over the limit, which is never cut either.
//! - **Read as untrusted:** an unknown key, a wrong type or a text over the limit makes the file
//!   unreadable ([`Kept::Unreadable`]); the next run writes over it.
//!
//! The file's name is the panel's id, checked ([`model::is_id`]) before any path is made of it.

use crate::model;
use papote_plugin_support::stored_file::replace;
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{ErrorKind, Read};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The folder of the outputs, in `.papote/dashboard`.
pub const DIR: &str = "local";
/// The file that keeps the folder out of git, and what it holds.
pub const IGNORE: &str = ".gitignore";
pub const IGNORE_ALL: &str = "*\n";
/// The format of an output file.
pub const FORMAT: u64 = 1;
/// The setting `maxOutputKB`'s maximum in the manifest: `ui-markdown` draws no more.
pub const MAX_OUTPUT_KB: usize = 512;
/// A file is read up to this size: the longest text with every byte escaped (`\u00XX`), and the
/// few other keys.
const MAX_FILE: u64 = (MAX_OUTPUT_KB as u64) * 1024 * 6 + 4096;

/// One note's last output on this computer.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub text: String,
    /// The run that wrote it; `None` for a text the person wrote before automating the note.
    pub run: Option<String>,
    /// When, in UTC (`2026-12-13T06:31:04Z`).
    pub written_at: String,
}

/// What reading a note's output found.
#[derive(Debug, PartialEq)]
pub enum Kept {
    /// No output on this computer yet.
    Missing,
    Read(Output),
    /// It cannot be used: why, for the log.
    Unreadable(String),
}

/// Whether a `.gitignore` holding `text` ignores every file beside it: its last rule (comments
/// and blank lines aside) is `*`, which no later `!` undoes.
fn ignores_all(text: &str) -> bool {
    text.lines().map(str::trim).rfind(|l| !l.is_empty() && !l.starts_with('#')) == Some("*")
}

/// "Too large: 40 KB, at most 32 KB" when `text` is over `max_kb`: such a text is not written.
pub fn too_large(text: &str, max_kb: usize) -> Option<String> {
    (text.len() > max_kb.saturating_mul(1024)).then(|| format!("Too large: {} KB, at most {max_kb} KB", text.len().div_ceil(1024)))
}

/// `secs` after 1970 as `YYYY-MM-DDTHH:MM:SSZ` (the days to a date: Howard Hinnant's algorithm).
pub fn timestamp(secs: u64) -> String {
    let (days, rem) = (secs / 86_400, secs % 86_400);
    let z = days + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + u64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// Now, as [`timestamp`] writes it.
pub fn now() -> String {
    timestamp(SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()))
}

fn is_timestamp(s: &str) -> bool {
    s.len() == 20
        && s.bytes().enumerate().all(|(i, c)| match i {
            4 | 7 => c == b'-',
            10 => c == b'T',
            13 | 16 => c == b':',
            19 => c == b'Z',
            _ => c.is_ascii_digit(),
        })
}

/// Reads an output file's text; `Err` says why it is not one.
pub fn parse(text: &str, max_kb: usize) -> Result<Output, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("it is not valid JSON ({e})"))?;
    let o = v.as_object().ok_or("it is not a JSON object")?;
    if o.get("version").and_then(Value::as_u64) != Some(FORMAT) {
        return Err(format!("its \"version\" is not {FORMAT}"));
    }
    if let Some(k) = o.keys().find(|k| !["version", "text", "run", "writtenAt"].contains(&k.as_str())) {
        return Err(format!("it has a key {k:?} this version does not know"));
    }
    let text = o.get("text").and_then(Value::as_str).ok_or("it has no string \"text\"")?;
    if let Some(why) = too_large(text, max_kb) {
        return Err(format!("its text is too large ({why})"));
    }
    let run = match o.get("run") {
        Some(Value::Null) => None,
        Some(Value::String(r)) if (1..=128).contains(&r.len()) && !r.chars().any(char::is_control) => Some(r.clone()),
        _ => return Err("its \"run\" is neither a run's id nor null".into()),
    };
    let written_at = o.get("writtenAt").and_then(Value::as_str).filter(|s| is_timestamp(s));
    let written_at = written_at.ok_or("its \"writtenAt\" is not a time written 2026-12-13T06:31:04Z")?;
    Ok(Output {
        text: text.to_owned(),
        run,
        written_at: written_at.to_owned(),
    })
}

/// The folder of the outputs.
pub struct Outputs {
    dir: PathBuf,
}

impl Outputs {
    pub fn new(dir: impl Into<PathBuf>) -> Outputs {
        Outputs { dir: dir.into() }
    }

    /// `<panel>.json`, for a panel id only, written so that ids differing only in case never
    /// name one file where names ignore case (Windows, macOS): each capital is `^` and its
    /// small letter (`p_aB` is `p_a^b.json`).
    fn file(panel: &str) -> Result<String, String> {
        if !model::is_id(panel, 'p') {
            return Err(format!("{panel:?} is not a panel's id"));
        }
        let mut name = String::with_capacity(panel.len() + 6);
        for c in panel.chars() {
            if c.is_ascii_uppercase() {
                name.push('^');
                name.push(c.to_ascii_lowercase());
            } else {
                name.push(c);
            }
        }
        name.push_str(".json");
        Ok(name)
    }

    /// The panel id a file's name without `.json` stands for ([`Outputs::file`]); `None` for a
    /// name no id is written as.
    fn panel_of(stem: &str) -> Option<String> {
        let mut id = String::with_capacity(stem.len());
        let mut chars = stem.chars();
        while let Some(c) = chars.next() {
            match c {
                '^' => match chars.next() {
                    Some(small) if small.is_ascii_lowercase() => id.push(small.to_ascii_uppercase()),
                    _ => return None,
                },
                c if c.is_ascii_uppercase() => return None,
                c => id.push(c),
            }
        }
        model::is_id(&id, 'p').then_some(id)
    }

    /// Reads the output of `panel`, refusing a text over `max_kb`.
    pub fn read(&self, panel: &str, max_kb: usize) -> Kept {
        let name = match Self::file(panel) {
            Ok(name) => name,
            Err(why) => return Kept::Unreadable(why),
        };
        let f = match std::fs::File::open(self.dir.join(name)) {
            Ok(f) => f,
            Err(e) if e.kind() == ErrorKind::NotFound => return Kept::Missing,
            Err(e) => return Kept::Unreadable(format!("it could not be opened: {e}")),
        };
        let mut bytes = Vec::new();
        if let Err(e) = f.take(MAX_FILE + 1).read_to_end(&mut bytes) {
            return Kept::Unreadable(format!("it could not be read: {e}"));
        }
        if bytes.len() as u64 > MAX_FILE {
            return Kept::Unreadable("it is larger than any output".into());
        }
        let Ok(text) = String::from_utf8(bytes) else {
            return Kept::Unreadable("it is not UTF-8 text".into());
        };
        match parse(&text, max_kb) {
            Ok(output) => Kept::Read(output),
            Err(why) => Kept::Unreadable(why),
        }
    }

    /// Writes `text` as the output of `panel`, over what was there, readable or not. `Err` is one
    /// sentence: [`too_large`]'s when `text` is over `max_kb` (nothing is written, nothing cut).
    pub fn write(&self, panel: &str, text: &str, run: Option<&str>, written_at: &str, max_kb: usize) -> Result<(), String> {
        let name = Self::file(panel)?;
        if let Some(why) = too_large(text, max_kb) {
            return Err(why);
        }
        let failed = |e: std::io::Error| format!("could not write .papote/dashboard/{DIR}/{name}: {e}");
        std::fs::create_dir_all(&self.dir).map_err(failed)?;
        self.ignore_all()
            .map_err(|e| format!("could not write .papote/dashboard/{DIR}/{IGNORE}: {e}"))?;
        let v = json!({ "version": FORMAT, "text": text, "run": run, "writtenAt": written_at });
        let mut file = serde_json::to_string_pretty(&v).unwrap_or_default();
        file.push('\n');
        replace(&self.dir, &name, &file).map_err(failed)
    }

    /// Makes `local/.gitignore` ignore everything: written when missing; when it is there and its
    /// last rule is not `*` (empty, comments only, a rule of the person's or a `!` after it), `*`
    /// is added at its end, what it held kept.
    fn ignore_all(&self) -> std::io::Result<()> {
        let ignore = self.dir.join(IGNORE);
        let held = match std::fs::read_to_string(&ignore) {
            Ok(held) => held,
            Err(e) if e.kind() == ErrorKind::NotFound => String::new(),
            Err(e) => return Err(e),
        };
        if ignores_all(&held) {
            return Ok(());
        }
        let gap = if held.is_empty() || held.ends_with('\n') { "" } else { "\n" };
        // Through a temporary file and a rename: a write cut short never leaves the file
        // emptied, which would let git take the outputs already there.
        replace(&self.dir, IGNORE, format!("{held}{gap}{IGNORE_ALL}"))
    }

    /// Deletes the output of `panel`; `false` when it had none.
    pub fn remove(&self, panel: &str) -> Result<bool, String> {
        let name = Self::file(panel)?;
        match std::fs::remove_file(self.dir.join(&name)) {
            Ok(()) => Ok(true),
            Err(e) if e.kind() == ErrorKind::NotFound => Ok(false),
            Err(e) => Err(format!("could not delete .papote/dashboard/{DIR}/{name}: {e}")),
        }
    }

    /// Deletes the output of every panel not in `keep` (gone, or no longer automated) and the
    /// temporary files a killed write left; answers the panels whose output went, sorted.
    /// Anything else in the folder is left alone.
    pub fn sweep(&self, keep: &HashSet<&str>) -> Vec<String> {
        let Ok(entries) = std::fs::read_dir(&self.dir) else { return Vec::new() };
        let mut gone = Vec::new();
        for e in entries.flatten() {
            let name = e.file_name();
            let name = name.to_string_lossy();
            let stale = name
                .strip_prefix('.')
                .and_then(|n| n.split_once(".json."))
                .is_some_and(|(stem, rest)| Self::panel_of(stem).is_some() && rest.ends_with(".tmp"));
            if stale {
                let _ = std::fs::remove_file(e.path());
                continue;
            }
            let Some(id) = name.strip_suffix(".json").and_then(Self::panel_of) else {
                continue;
            };
            if !keep.contains(id.as_str()) && std::fs::remove_file(e.path()).is_ok() {
                gone.push(id);
            }
        }
        gone.sort_unstable();
        gone
    }
}

#[cfg(test)]
mod tests;
