//! A text Files keeps and shows read-only in the editor's buffer mode: what a held proposal would
//! give ([`crate::proposals::source`]) and an instruction text a reply was sent ([`crate::sent`]).
//! The answers of a source's `.open` and `.read`, as `editor.open` and `editor.read` give them
//! (wiki: Code editor widget › The document): the text itself up to
//! [`crate::editor::INLINE_BYTES`], a larger one in parts of at most
//! [`crate::editor::PART_BYTES`].

use crate::editor::{INLINE_BYTES, PART_BYTES};
use crate::workspace::opt_usize;
use papote_plugin_sdk::Args;
use serde_json::{Value, json};

/// `.open`'s answer for `text` (as the editor holds it: `\n` line ends), whose version is
/// `version` and whose line ends were `eol` where it comes from.
pub fn open(version: &str, text: &str, eol: &str) -> Value {
    let lines = text.split('\n').count();
    let mut answer = json!({ "version": version, "size": text.len(), "lines": lines, "eol": eol, "encoding": "utf-8", "mode": "buffer", "readOnly": true });
    if text.len() as u64 <= INLINE_BYTES {
        answer["text"] = json!(text);
    }
    answer
}

/// `.read`'s answer: the lines `from` to `to` of `args` (1-based, inclusive) of `text`, joined by
/// `\n`, cut at [`PART_BYTES`] but always one line.
pub fn read(version: &str, text: &str, args: &Args) -> Result<Value, String> {
    let from = opt_usize(args, "from", 1)?.ok_or("from is required")?;
    let to = opt_usize(args, "to", 1)?.ok_or("to is required")?;
    let mut out = String::new();
    let mut last = from - 1;
    for (i, line) in text.split('\n').enumerate().skip(from - 1).take(to.saturating_sub(from) + 1) {
        if i + 1 > from && out.len() + line.len() + 1 > PART_BYTES {
            break;
        }
        if i + 1 > from {
            out.push('\n');
        }
        out.push_str(line);
        last = i + 1;
    }
    Ok(json!({ "version": version, "from": from, "to": last, "text": out }))
}
