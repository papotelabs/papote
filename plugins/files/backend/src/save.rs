//! `editor.save`, the save of the Files tab's editor (wiki: Code editor widget › The document:
//! open, read, save; the contract in packages/plugin/src/editor.ts).
//!
//! The widget sends the changes since `base`, the version it opened or last saved, never the
//! text. The rule of decision 16 (and decision 2, "check the file again before every save"):
//! when the file's content is no longer `base`, nothing is written and the answer is
//! `{ conflict: { version } }`; the widget keeps the buffer and tells the view, which says so.
//!
//! The changes are offsets in UTF-16 code units against the text as the editor holds it: the
//! BOM left out and every `\r\n` read as one `\n` (editor.rs). They are applied to the file's
//! own text, so the lines nobody touched keep their line ending byte for byte and the BOM
//! stays; inserted text takes the file's usual ending. Only UTF-8 text is saved (a file in
//! another encoding opens read-only).
//!
//! **A line over 1 MiB** ([`crate::editor::long_line`]): `editor.read` cuts it, so the editor
//! opens such a file read-only. A save against one is refused (`long-line`), whatever sent it:
//! its offsets would be those of the cut text. A save whose result has such a line (a pasted
//! line, lines joined, the save chain's text) is refused too, so the editor never writes a file
//! whose next save it would refuse; the text stays in the buffer, and the message says to break
//! the line.
//!
//! **The save chain** (`files.save.transform`, Files' setting `formatOnSave`): the text being
//! saved goes through the chain's contributors before it is written, and what they changed is
//! written and answered as `transform` (changes against the text saved), which the widget applies
//! to the buffer. A contributor that fails stops the save: nothing is written, the error is shown.

use crate::bases::Bases;
use crate::doc::{Doc, in_eol};
use crate::editor::long_line;
use crate::limits::Limits;
use crate::textdiff;
use crate::workspace::{Workspace, human_size, io_error, is_binary, opt_usize, version_of};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// The parts of a save too large for one call (`{ part, of, text }`), gathered until the last.
#[derive(Debug, Default)]
pub struct Parts {
    key: Option<(String, String, u64, usize)>,
    texts: Vec<String>,
}

/// A change against the editor's text.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub from: usize,
    pub to: usize,
    pub insert: String,
}

/// The code of a save refused for a line the editor cannot hold whole.
const LONG_LINE: &str = "long-line";

/// A refusal the widget shows as `error { code, message }`.
fn refused(code: &str, message: String) -> Value {
    json!({ "error": { "code": code, "message": message } })
}

/// The save chain: the editor's text of a path in, the text to write out (`None`: unchanged), or
/// why nothing must be written.
pub type Chain<'a> = dyn FnMut(&str, &str) -> Result<Option<String>, String> + 'a;

/// `editor.save { path, base, rev, changes }`, or one part `{ path, base, rev, part, of, text }`.
pub fn save(ws: &Workspace, limits: &Limits, bases: &Bases, parts: &mut Parts, params: &Value, chain: &mut Chain) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path", "base", "rev", "changes", "part", "of", "text"], "this tool")?;
    let path = args.string("path")?;
    let base = args.string("base")?;
    let rev = args.opt_int_at_least("rev", 0)?.unwrap_or(0);
    let changes = match params.get("changes") {
        Some(c) => parse_changes(c)?,
        None => {
            let part = opt_usize(&args, "part", 0)?.ok_or("give changes, or part, of and text")?;
            let of = opt_usize(&args, "of", 1)?.ok_or("of is required with part")?;
            let text = args.string("text")?;
            match gather(parts, (path.to_owned(), base.to_owned(), rev, of), part, text.to_owned())? {
                Some(json) => {
                    let value: Value = serde_json::from_str(&json).map_err(|e| format!("the parts of the save are not JSON: {e}"))?;
                    parse_changes(&value)?
                }
                None => return Ok(json!({ "part": part })),
            }
        }
    };
    let t = ws.resolve(path)?;
    let rel = t.rel.as_str();
    let meta = match std::fs::metadata(&t.abs) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(refused(
                "gone",
                format!("{rel} was deleted or moved since it was opened; your text is kept, not saved"),
            ));
        }
        Err(e) => return Err(io_error(rel, &e)),
    };
    if meta.is_dir() {
        return Err(format!("{rel} is a folder"));
    }
    if meta.len() > limits.max_open_bytes() {
        return Ok(refused(
            "too-large",
            format!(
                "{rel} is {} on disk now, over the {} MB the editor opens: not saved",
                human_size(meta.len()),
                limits.max_open_mb
            ),
        ));
    }
    let bytes = std::fs::read(&t.abs).map_err(|e| io_error(rel, &e))?;
    let now = version_of(&bytes);
    if now != base {
        return Ok(json!({ "conflict": { "version": now } }));
    }
    if is_binary(&bytes) {
        return Ok(refused("binary", format!("{rel} is a binary file: Files does not save it")));
    }
    // The editor holds such a file cut (it opens read-only): its offsets are not the file's.
    if let Some(n) = long_line(&bytes) {
        return Ok(refused(
            LONG_LINE,
            format!("line {n} of {rel} is over 1 MB on disk, and the editor holds only its start: a save would damage the file. Your text is kept, not saved"),
        ));
    }
    let doc = Doc::parse(&bytes).map_err(|e| format!("{rel}: {e}"))?;
    let text = apply(&doc.text, &changes, doc.eol()).map_err(|e| format!("{rel}: {e}; nothing was saved"))?;
    let mut out = Doc { bom: doc.bom, text }.to_bytes();
    // Nor is a file written that the editor could not save again: the buffer keeps the text.
    if let Some(n) = long_line(&out) {
        return Ok(refused(
            LONG_LINE,
            format!(
                "line {n} is over 1 MB, more than the editor can open for editing: break it into shorter lines, then save again. Your text is kept, not saved"
            ),
        ));
    }
    let saved = crate::editor::editor_text(&out);
    let transform = match chain(rel, &saved) {
        Err(why) => return Ok(refused("transform", format!("{why}; {rel} was not saved"))),
        Ok(None) => Vec::new(),
        Ok(Some(after)) => {
            // As the editor holds text, each `\r\n` one `\n`: a chain that answers Windows endings
            // changed no line by that, and a change must not carry a `\r` cut from its `\n`.
            let after = after.replace("\r\n", "\n");
            let changes = textdiff::changes(&saved, &after).unwrap_or_else(|| {
                vec![Change {
                    from: 0,
                    to: saved.encode_utf16().count(),
                    insert: after,
                }]
            });
            // The widget applies them under a cursor, and over what is typed while the save runs.
            let changes = textdiff::tighten(&saved, changes);
            let doc = Doc::parse(&out).map_err(|e| format!("{rel}: {e}"))?;
            let text = apply(&doc.text, &changes, doc.eol()).map_err(|e| format!("{rel}: the save chain's text does not fit ({e}); nothing was saved"))?;
            out = Doc { bom: doc.bom, text }.to_bytes();
            if let Some(n) = long_line(&out) {
                return Ok(refused(
                    LONG_LINE,
                    format!("the save chain made line {n} longer than 1 MB, more than the editor can open for editing; {rel} was not saved, your text is kept"),
                ));
            }
            changes
        }
    };
    // The chain's contributors can take seconds: the file is checked again just before the write.
    match std::fs::read(&t.abs) {
        Ok(again) if version_of(&again) != now => return Ok(json!({ "conflict": { "version": version_of(&again) } })),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return Ok(refused(
                "gone",
                format!("{rel} was deleted or moved since it was opened; your text is kept, not saved"),
            ));
        }
        Err(e) => return Err(io_error(rel, &e)),
    }
    crate::workspace::write_atomic(&t.abs, &out).map_err(|e| io_error(rel, &e))?;
    let version = version_of(&out);
    // The editor's new base: the next `changes` starts from it.
    bases.keep(&version, &crate::editor::editor_text(&out));
    if transform.is_empty() {
        return Ok(json!({ "version": version }));
    }
    let list: Vec<Value> = transform.iter().map(|c| json!({ "from": c.from, "to": c.to, "insert": c.insert })).collect();
    Ok(json!({ "version": version, "transform": list }))
}

/// Keeps one part; answers the whole JSON once the last has come. A part out of order, or of
/// another save, starts again from part 0 or is refused.
fn gather(parts: &mut Parts, key: (String, String, u64, usize), part: usize, text: String) -> Result<Option<String>, String> {
    if part == 0 {
        parts.key = Some(key.clone());
        parts.texts.clear();
    }
    if parts.key.as_ref() != Some(&key) || parts.texts.len() != part || part >= key.3 {
        *parts = Parts::default();
        return Err(format!("part {part} of {} came out of order: save again", key.3));
    }
    parts.texts.push(text);
    if parts.texts.len() < key.3 {
        return Ok(None);
    }
    let json = parts.texts.concat();
    *parts = Parts::default();
    Ok(Some(json))
}

/// `[{ from, to, insert }]`, sorted and not overlapping.
pub fn parse_changes(v: &Value) -> Result<Vec<Change>, String> {
    let list = v.as_array().ok_or("changes must be a list")?;
    let mut out: Vec<Change> = Vec::with_capacity(list.len());
    for c in list {
        let from = c["from"].as_u64().ok_or("a change needs from")? as usize;
        let to = c["to"].as_u64().ok_or("a change needs to")? as usize;
        let insert = c["insert"].as_str().ok_or("a change needs insert")?.to_owned();
        if to < from || out.last().is_some_and(|last| from < last.to) {
            return Err("changes must be sorted and must not overlap".into());
        }
        out.push(Change { from, to, insert });
    }
    Ok(out)
}

/// Applies `changes` (UTF-16 offsets into the editor's text: `text` with each `\r\n` read as
/// one unit) to `text`, keeping the endings of the text left alone; inserted lines end in `eol`.
pub fn apply(text: &str, changes: &[Change], eol: &str) -> Result<String, String> {
    let mut out = String::with_capacity(text.len());
    let mut cursor = Cursor { text, byte: 0, unit: 0 };
    for c in changes {
        let start = cursor.byte;
        let from = cursor.advance(c.from)?;
        out.push_str(&text[start..from]);
        cursor.advance(c.to)?;
        out.push_str(&in_eol(&c.insert, eol));
    }
    out.push_str(&text[cursor.byte..]);
    Ok(out)
}

/// A place in the file's text, in bytes and in the editor's UTF-16 units.
struct Cursor<'a> {
    text: &'a str,
    byte: usize,
    unit: usize,
}

impl Cursor<'_> {
    /// Moves to the editor's offset `unit`; answers the byte offset there.
    fn advance(&mut self, unit: usize) -> Result<usize, String> {
        let mut chars = self.text[self.byte..].chars().peekable();
        while self.unit < unit {
            let Some(c) = chars.next() else {
                return Err(format!("a change reaches offset {unit}, past the end of the text"));
            };
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
                self.byte += 2;
                self.unit += 1;
            } else {
                self.byte += c.len_utf8();
                self.unit += c.len_utf16();
            }
        }
        if self.unit != unit {
            return Err(format!("offset {unit} falls inside a character"));
        }
        Ok(self.byte)
    }
}
