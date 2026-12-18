//! Where a call is about: the place, the text and the ranges in them, as the editor and the server write them.

use serde_json::{Value, json};

use crate::host::Host;
use crate::server::Server;
use crate::session::{Failure, Session};
use crate::tools::Spot;

/// The `textDocument/*Position` params of a spot, after telling the server the file's text: the
/// unsaved `args.text` of a live call, else the file on disk.
pub(super) fn place<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    spot: &Spot,
    params: &Value,
) -> Result<Value, Failure> {
    let uri = synced(session, host, &spot.path, params)?;
    Ok(
        json!({ "textDocument": { "uri": uri }, "position": { "line": spot.line - 1, "character": spot.col } }),
    )
}

/// Tells the server the text a call is about, and answers the file's URI.
pub(super) fn synced<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<String, Failure> {
    match params.pointer("/args/text") {
        None | Some(Value::Null) => session.sync(host, path),
        Some(Value::String(text)) => session.sync_text(path, text),
        Some(_) => Err(Failure::Error("args.text must be a string".to_owned())),
    }
}

pub(super) fn spot_of(path: &str, params: &Value) -> Result<Spot, Failure> {
    let at = |key: &str| {
        params
            .pointer(&format!("/args/position/{key}"))
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
    };
    match (at("line"), at("col")) {
        (Some(line), Some(col)) if line >= 1 => Ok(Spot {
            path: path.to_owned(),
            line,
            col,
        }),
        _ => Err(Failure::Error(
            "args.position { line, col } is required".to_owned(),
        )),
    }
}
/// An LSP range as the editor's `{ from, to }`, lines from 1.
pub(super) fn line_cols(range: &Value) -> Option<Value> {
    let at = |pointer: &str| range.pointer(pointer).and_then(Value::as_u64);
    Some(json!({
        "from": { "line": at("/start/line")?.checked_add(1)?, "col": at("/start/character")? },
        "to": { "line": at("/end/line")?.checked_add(1)?, "col": at("/end/character")? },
    }))
}

/// The editor's `trigger` (the character typed), when given.
pub(super) fn trigger_of(params: &Value) -> Option<&str> {
    params
        .pointer("/args/trigger")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
}

/// LSP `MarkupContent` or a plain string, as Markdown text.
pub(super) fn markup(value: Option<&Value>) -> Option<String> {
    let text = match value? {
        Value::String(text) => text.as_str(),
        other => other.get("value")?.as_str()?,
    };
    (!text.is_empty()).then(|| text.to_owned())
}
/// The text a call is about: the unsaved `args.text` of a live call, else the file on disk.
pub(super) fn text_of(host: &dyn Host, path: &str, params: &Value) -> Result<String, Failure> {
    match params.pointer("/args/text") {
        Some(Value::String(text)) => Ok(text.clone()),
        _ => host.read(path).map_err(Failure::Error),
    }
}

/// The byte offset in `line` of the UTF-16 column `col`, when it falls on a character.
pub(super) fn byte_at(line: &str, col: u64) -> Option<usize> {
    let mut units = 0u64;
    for (byte, c) in line.char_indices() {
        if units == col {
            return Some(byte);
        }
        units += c.len_utf16() as u64;
    }
    (units == col).then_some(line.len())
}

/// Line `n` (from 0) of `text`, without its ending.
pub(super) fn line_of(text: &str, n: u64) -> Option<&str> {
    let n = usize::try_from(n).ok()?;
    text.split('\n')
        .nth(n)
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
}
/// The `(line, character)` of `range`'s `start` or `end`.
pub(super) fn range_end(range: &Value, which: &str) -> Option<(u64, u64)> {
    Some((
        range.pointer(&format!("/{which}/line"))?.as_u64()?,
        range.pointer(&format!("/{which}/character"))?.as_u64()?,
    ))
}
