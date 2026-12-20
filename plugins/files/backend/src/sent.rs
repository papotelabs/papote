//! The instructions a reply's model call was sent, shown in the Files tab: the whole system
//! prompt, or one instruction file as read then, by the fingerprint Papote keeps it under. These
//! are no files of the workspace, and the file a text was read from may have changed since: the
//! shell reads the exact text from Papote (`conversation.promptText`), hands it to Files with
//! `sent.keep`, and opens the Files tab on `?sent=<fingerprint>`. The tab asks `sent.info`, then
//! shows the text in the editor's buffer mode, read-only (`sent.open`, `sent.read`): nothing to
//! save, nothing on disk to follow.
//!
//! A text is kept as given, in a file named by its fingerprint under the plugin's own data folder
//! (`/data/sent` in the component), so a reload of the tab or a restart of the component still
//! shows it. A reply made before Papote kept these texts has none (`text: null`): that is kept
//! too, as an empty marker, so the tab says so rather than that Files has lost the text. At most
//! [`KEPT`] entries and [`KEPT_BYTES`] bytes are kept, the oldest dropped first; a dropped one is
//! handed again when the person presses the reply's button again.
//!
//! Files does not check that a text has the fingerprint it is handed under: only the shell, which
//! read it from Papote by that fingerprint, calls `sent.keep`.

use crate::bases::trim_dir;
use crate::editor::editor_text;
use crate::kept_text;
use crate::workspace::{version_of, write_atomic};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// Entries (texts and markers) kept at most.
pub const KEPT: usize = 32;

/// Bytes kept at most, all texts together.
pub const KEPT_BYTES: u64 = 16 * 1024 * 1024;

/// The largest text kept: one over it is refused, and nothing is shown.
pub const MAX_TEXT_BYTES: usize = 4 * 1024 * 1024;

/// How many hex digits a fingerprint has (papote-core's `FINGERPRINT_DIGITS`: git's blob id).
pub const FINGERPRINT_DIGITS: usize = 40;

/// What `sent.open` and `sent.read` answer for a fingerprint with no text here.
const NOT_KEPT: &str = "this text is not kept in Files";

/// `fingerprint` when it has a fingerprint's shape, which is also safe as a file name.
fn checked(fingerprint: &str) -> Result<&str, String> {
    let hex = fingerprint.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if fingerprint.len() == FINGERPRINT_DIGITS && hex {
        Ok(fingerprint)
    } else {
        Err(format!("not a fingerprint: give its {FINGERPRINT_DIGITS} lowercase hex digits"))
    }
}

/// The line end of `raw`'s first line, as `editor.open` tells it.
fn eol_of(raw: &str) -> &'static str {
    match raw.find('\n') {
        Some(i) if raw[..i].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// The texts kept, in `dir`.
#[derive(Debug, Clone)]
pub struct Sent {
    dir: PathBuf,
}

impl Sent {
    pub fn new(dir: impl Into<PathBuf>) -> Sent {
        Sent { dir: dir.into() }
    }

    /// The file of a text.
    fn text_file(&self, fingerprint: &str) -> PathBuf {
        self.dir.join(format!("{fingerprint}.txt"))
    }

    /// The marker of a fingerprint Papote kept no text for.
    fn none_file(&self, fingerprint: &str) -> PathBuf {
        self.dir.join(format!("{fingerprint}.none"))
    }

    /// Writes an entry, after making room for it: the entry written is never the one dropped.
    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), String> {
        trim_dir(&self.dir, KEPT - 1, KEPT_BYTES.saturating_sub(bytes.len() as u64));
        std::fs::create_dir_all(&self.dir)
            .and_then(|()| write_atomic(path, bytes))
            .map_err(|e| format!("Files could not keep this text: {e}"))
    }

    /// `sent.keep { fingerprint, text }`: keeps `text` under `fingerprint`, or with `text: null`
    /// that Papote has none for it (a text already kept under it stays: it is that fingerprint's).
    /// Answers `{ stored }`: whether Files now has a text to show.
    pub fn keep(&self, params: &Value) -> Result<Value, String> {
        let args = Args::new(params);
        args.only_for(&["fingerprint", "text"], "this tool")?;
        let fingerprint = checked(args.string("fingerprint")?)?;
        let (text_file, none_file) = (self.text_file(fingerprint), self.none_file(fingerprint));
        match params.get("text") {
            Some(Value::String(text)) => {
                if text.len() > MAX_TEXT_BYTES {
                    return Err(format!("this text is too large to show: over {} MiB", MAX_TEXT_BYTES / (1024 * 1024)));
                }
                self.write(&text_file, text.as_bytes())?;
                // Best effort: `sent.info` looks for the text first.
                let _ = std::fs::remove_file(&none_file);
            }
            Some(Value::Null) => {
                if !text_file.is_file() {
                    self.write(&none_file, b"")?;
                }
            }
            _ => return Err("text is required: the text, or null when Papote kept none".into()),
        }
        Ok(json!({ "stored": text_file.is_file() }))
    }

    /// `sent.info { fingerprint }`: `{ state: "kept", size }` for a text to show, `{ state:
    /// "not-stored" }` when Papote had none, `{ state: "unknown" }` when Files was never handed
    /// it, or has dropped it since.
    pub fn info(&self, params: &Value) -> Result<Value, String> {
        let args = Args::new(params);
        args.only_for(&["fingerprint"], "this tool")?;
        let fingerprint = checked(args.string("fingerprint")?)?;
        Ok(match std::fs::metadata(self.text_file(fingerprint)) {
            Ok(meta) if meta.is_file() => json!({ "state": "kept", "size": meta.len() }),
            _ if self.none_file(fingerprint).is_file() => json!({ "state": "not-stored" }),
            _ => json!({ "state": "unknown" }),
        })
    }

    /// `sent.open { path }` answers as `editor.open` does, read-only; `sent.read { path, version,
    /// from, to }` as `editor.read`. `path` is the fingerprint: the editor names its document so.
    pub fn source(&self, method: &str, params: &Value) -> Result<Value, String> {
        let args = Args::new(params);
        let fingerprint = checked(args.string("path")?)?;
        let raw = std::fs::read_to_string(self.text_file(fingerprint)).map_err(|_| NOT_KEPT.to_owned())?;
        let version = version_of(raw.as_bytes());
        let text = editor_text(raw.as_bytes());
        if method == "open" {
            args.only_for(&["path"], "this tool")?;
            return Ok(kept_text::open(&version, &text, eol_of(&raw)));
        }
        args.only_for(&["path", "version", "from", "to"], "this tool")?;
        if args.string("version")? != version {
            return Err("changed: this text is another one now".into());
        }
        kept_text::read(&version, &text, &args)
    }
}
