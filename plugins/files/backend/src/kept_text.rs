//! A text Files keeps and shows read-only in the editor's buffer mode: what a held proposal would
//! give ([`crate::proposals::source`]) and an instruction text a reply was sent ([`crate::sent`]).
//! The answers of a source's `.open` and `.read`, as `editor.open` and `editor.read` give them
//! (wiki: Code editor widget › The document): the text itself up to
//! [`crate::editor::INLINE_BYTES`], a larger one in parts of at most
//! [`crate::editor::PART_BYTES`].

use crate::editor::{INLINE_BYTES, PART_BYTES, Taken};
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
/// `\n`, stopping before [`PART_BYTES`] but always holding line `from`, as `editor.read` does
/// ([`Taken::push`]): when that line alone passes it, only its start is answered, and `cut` names it.
pub fn read(version: &str, text: &str, args: &Args) -> Result<Value, String> {
    let from = opt_usize(args, "from", 1)?.ok_or("from is required")?;
    let to = opt_usize(args, "to", 1)?.ok_or("to is required")?;
    let mut taken = Taken::new(from);
    for (i, line) in text.split('\n').enumerate().skip(from - 1).take(to.saturating_sub(from) + 1) {
        if !taken.push(i + 1, line, PART_BYTES) {
            break;
        }
    }
    let mut answer = json!({ "version": version, "from": from, "to": taken.last, "text": taken.text });
    if let Some(n) = taken.cut {
        answer["cut"] = json!(n);
    }
    Ok(answer)
}
