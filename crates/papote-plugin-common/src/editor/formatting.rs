//! Formatting (on request and on save), inlay hints and folding ranges.

use serde_json::{Value, json};

use super::position::{byte_at, line_of, markup, range_end, synced, text_of};
use super::{EDITOR_TIMEOUT, FORMAT_SAVE_TIMEOUT, MAX_FOLDS, MAX_FORMAT_EDITS, MAX_HINTS};
use crate::host::Host;
use crate::server::Server;
use crate::session::{Failure, Session};

/// An LSP text edit: `((line, col), (line, col), newText)`, lines from 0.
pub(super) type TextEdit = ((u64, u64), (u64, u64), String);

/// The `FormattingOptions` of a `format` call: `args.options { tabSize, insertSpaces }` (4 and
/// spaces when not given).
pub(super) fn formatting_options(params: &Value) -> Value {
    let size = params
        .pointer("/args/options/tabSize")
        .and_then(Value::as_u64)
        .filter(|n| (1..=64).contains(n))
        .unwrap_or(4);
    let spaces = params
        .pointer("/args/options/insertSpaces")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    json!({ "tabSize": size, "insertSpaces": spaces })
}

/// An LSP `TextEdit[]` as sorted, non-overlapping `((line, col), (line, col), newText)`, lines
/// from 0; a malformed or overlapping edit is left out and the list is cut at `max`.
pub(super) fn text_edits(answer: &Value, max: usize) -> Vec<TextEdit> {
    let mut list: Vec<_> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| {
            Some((
                range_end(e.get("range")?, "start")?,
                range_end(e.get("range")?, "end")?,
                e.get("newText")?.as_str()?.to_owned(),
            ))
        })
        .collect();
    list.sort_by_key(|e| (e.0, e.1));
    let mut out: Vec<TextEdit> = Vec::new();
    for edit in list {
        if out.last().is_some_and(|last| edit.0 < last.1) {
            continue;
        }
        out.push(edit);
    }
    out.truncate(max);
    out
}

/// `textDocument/formatting`, or `rangeFormatting` with `args.range`: the text changes, against
/// the text the call is about, each `{ from, to, insert }`.
pub(super) fn format<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let uri = synced(session, host, path, params)?;
    let mut request = json!({
        "textDocument": { "uri": uri },
        "options": formatting_options(params),
    });
    let method = match params.pointer("/args/range") {
        None | Some(Value::Null) => "textDocument/formatting",
        Some(r) => {
            let at = |p: &str| r.pointer(p).and_then(Value::as_u64);
            match (
                at("/from/line"),
                at("/from/col"),
                at("/to/line"),
                at("/to/col"),
            ) {
                (Some(a), Some(b), Some(c), Some(d)) if a >= 1 && c >= 1 => {
                    request["range"] = json!({
                        "start": { "line": a - 1, "character": b },
                        "end": { "line": c - 1, "character": d },
                    });
                    "textDocument/rangeFormatting"
                }
                _ => {
                    return Err(Failure::Error(
                        "args.range must be { from: { line, col }, to: { line, col } }".to_owned(),
                    ));
                }
            }
        }
    };
    let answer = session.request(method, request, EDITOR_TIMEOUT)?;
    Ok(text_edits(&answer, MAX_FORMAT_EDITS)
        .into_iter()
        .map(|(from, to, insert)| {
            json!({
                "from": { "line": from.0 + 1, "col": from.1 },
                "to": { "line": to.0 + 1, "col": to.1 },
                "insert": insert,
            })
        })
        .collect())
}

/// `text` with the `edits` (sorted, not overlapping, from [`text_edits`]) applied; `None` when
/// one does not fall in the text.
pub(super) fn apply_edits(text: &str, edits: &[TextEdit]) -> Option<String> {
    let mut starts = vec![0usize];
    starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
    let offset = |(line, col): (u64, u64)| -> Option<usize> {
        let start = *starts.get(usize::try_from(line).ok()?)?;
        let end = starts
            .get(usize::try_from(line).ok()?.checked_add(1)?)
            .map_or(text.len(), |next| next - 1);
        let row = &text[start..end];
        let row = row.strip_suffix('\r').unwrap_or(row);
        Some(start + byte_at(row, col)?)
    };
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (from, to, insert) in edits {
        let (a, b) = (offset(*from)?, offset(*to)?);
        if a < done || b < a {
            return None;
        }
        out.push_str(&text[done..a]);
        out.push_str(insert);
        done = b;
    }
    out.push_str(&text[done..]);
    Some(out)
}

/// The save chain's step: `args { path, text }` formatted by the server (`textDocument/formatting`
/// on that text), answered as the same `args` with the new `text`. Any failure, a server that
/// cannot format, a timeout (5 s) or an edit that does not fit gives the text back unchanged: a
/// formatter never keeps a file from being saved.
pub(super) fn format_on_save<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Value {
    let mut args = params.get("args").cloned().unwrap_or_else(|| json!({}));
    let Some(Value::String(text)) = params.pointer("/args/text") else {
        return args;
    };
    let formatted = (|| {
        let uri = synced(session, host, path, params).ok()?;
        let request = json!({
            "textDocument": { "uri": uri },
            "options": formatting_options(params),
        });
        let answer = session
            .request("textDocument/formatting", request, FORMAT_SAVE_TIMEOUT)
            .ok()?;
        apply_edits(text, &text_edits(&answer, MAX_FORMAT_EDITS))
    })();
    if let Some(formatted) = formatted {
        args["text"] = json!(formatted);
    }
    args
}

/// A label of an LSP `InlayHint`: a string, or the `value`s of its parts joined.
pub(super) fn hint_label(label: &Value) -> Option<String> {
    let text = match label {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter_map(|p| p.get("value").and_then(Value::as_str))
            .collect(),
        _ => return None,
    };
    (!text.is_empty()).then_some(text)
}

/// `textDocument/inlayHint` over the whole file: each `{ at, label, kind?, paddingLeft?,
/// paddingRight?, tooltip? }`.
pub(super) fn inlay_hints<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let uri = synced(session, host, path, params)?;
    let text = text_of(host, path, params)?;
    let last = u64::try_from(text.matches('\n').count()).unwrap_or(u64::MAX);
    let tail = line_of(&text, last).unwrap_or_default();
    let end_col = u64::try_from(tail.encode_utf16().count()).unwrap_or(0);
    let request = json!({
        "textDocument": { "uri": uri },
        "range": {
            "start": { "line": 0, "character": 0 },
            "end": { "line": last, "character": end_col },
        },
    });
    let answer = session.request("textDocument/inlayHint", request, EDITOR_TIMEOUT)?;
    Ok(answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|h| {
            let line = h.pointer("/position/line")?.as_u64()?.checked_add(1)?;
            let col = h.pointer("/position/character")?.as_u64()?;
            let mut out = json!({
                "at": { "line": line, "col": col },
                "label": hint_label(h.get("label")?)?,
            });
            match h.get("kind").and_then(Value::as_u64) {
                Some(1) => out["kind"] = json!("type"),
                Some(2) => out["kind"] = json!("parameter"),
                _ => {}
            }
            for (from, to) in [
                ("paddingLeft", "paddingLeft"),
                ("paddingRight", "paddingRight"),
            ] {
                if let Some(b) = h.get(from).and_then(Value::as_bool) {
                    out[to] = json!(b);
                }
            }
            if let Some(tip) = markup(h.get("tooltip")) {
                out["tooltip"] = json!(tip);
            }
            Some(out)
        })
        .take(MAX_HINTS)
        .collect())
}

/// `textDocument/foldingRange`: each `{ from, to, kind? }`, lines from 1 (a range of one line is
/// left out).
pub(super) fn folding<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let uri = synced(session, host, path, params)?;
    let request = json!({ "textDocument": { "uri": uri } });
    let answer = session.request("textDocument/foldingRange", request, EDITOR_TIMEOUT)?;
    Ok(answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|r| {
            let from = r.get("startLine")?.as_u64()?.checked_add(1)?;
            let to = r.get("endLine")?.as_u64()?.checked_add(1)?;
            if to <= from {
                return None;
            }
            let mut out = json!({ "from": from, "to": to });
            if let Some(kind) = r
                .get("kind")
                .and_then(Value::as_str)
                .filter(|k| ["comment", "imports", "region"].contains(k))
            {
                out["kind"] = json!(kind);
            }
            Some(out)
        })
        .take(MAX_FOLDS)
        .collect())
}
