//! `editor.applyEdits`: edits an extension proposed (a rename, a code action) for files the
//! editor does not hold open, written to disk. The widget applies the edits of the file it shows
//! to its own buffer; Files writes the others.
//!
//! `{ edits: [{ path, changes: [{ from: { line, col }, to: { line, col }, insert }] }], versions?:
//! { [path]: version } }` answers `{ written: [{ path, version }], failed: [{ path, code,
//! message }] }`. Lines count from 1 and columns from 0 in UTF-16 units, against the file's current
//! text; the changes are sorted and do not overlap. Each file is its own outcome: one that fails
//! leaves the others written. A `code` is `refused` (outside the folder, in `.git`, through a
//! link), `gone`, `changed` (its version is not the one given), `binary`, `not-utf8`, `invalid`
//! (changes that do not fit the text) or `io`.

use crate::doc::Doc;
use crate::save::{Change, apply};
use crate::workspace::{Workspace, io_error, is_binary, refuse_git, version_of, write_atomic};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};

/// One file that was not written: why, as a code and a message.
type Failed = (&'static str, String);

/// `editor.applyEdits`. The paths written are answered too in `written`, for the caller to tell
/// the view (`disk`).
pub fn apply_edits(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["edits", "versions"], "this tool")?;
    let edits = params
        .get("edits")
        .and_then(Value::as_array)
        .ok_or("edits must be a list of { path, changes }")?;
    let versions = match params.get("versions") {
        None | Some(Value::Null) => None,
        Some(Value::Object(map)) => Some(map),
        Some(_) => return Err("versions must be an object of versions by path".into()),
    };
    let mut written: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for edit in edits {
        let path = edit.get("path").and_then(Value::as_str).ok_or("an edit needs a path")?;
        let changes = edit.get("changes").ok_or_else(|| format!("{path}: an edit needs changes"))?;
        let version = versions.and_then(|v| v.get(path)).and_then(Value::as_str);
        let outcome = if seen.iter().any(|p| p == path) {
            Err(("invalid", format!("{path} is edited twice in one call: give its changes together")))
        } else {
            seen.push(path.to_owned());
            write_one(ws, path, changes, version)
        };
        match outcome {
            Ok(version) => written.push(json!({ "path": path, "version": version })),
            Err((code, message)) => failed.push(json!({ "path": path, "code": code, "message": message })),
        }
    }
    Ok(json!({ "written": written, "failed": failed }))
}

/// Edits one file on disk; its new version.
fn write_one(ws: &Workspace, path: &str, changes: &Value, version: Option<&str>) -> Result<String, Failed> {
    let refused = |why: String| ("refused", why);
    let t = ws.resolve(path).map_err(refused)?;
    refuse_git(&t.rel).map_err(refused)?;
    ws.refuse_links(&t.rel, true, "nothing was changed").map_err(refused)?;
    let rel = t.rel.as_str();
    let read = |abs: &std::path::Path| {
        std::fs::read(abs).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => ("gone", format!("{rel} was deleted or moved")),
            _ => ("io", io_error(rel, &e)),
        })
    };
    let bytes = read(&t.abs)?;
    let now = version_of(&bytes);
    if version.is_some_and(|v| v != now) {
        return Err(("changed", format!("{rel} changed since the edits were worked out; nothing was changed")));
    }
    if is_binary(&bytes) {
        return Err(("binary", format!("{rel} is a binary file: Files does not edit it")));
    }
    let doc = Doc::parse(&bytes).map_err(|e| ("not-utf8", format!("{rel}: {e}")))?;
    let list = offsets(&doc, changes).map_err(|e| ("invalid", format!("{rel}: {e}; nothing was changed")))?;
    let text = apply(&doc.text, &list, doc.eol()).map_err(|e| ("invalid", format!("{rel}: {e}; nothing was changed")))?;
    let out = Doc { bom: doc.bom, text }.to_bytes();
    // Checked again just before the write, as a save is.
    if version_of(&read(&t.abs)?) != now {
        return Err(("changed", format!("{rel} changed while the edits were applied; nothing was changed")));
    }
    write_atomic(&t.abs, &out).map_err(|e| ("io", io_error(rel, &e)))?;
    Ok(version_of(&out))
}

/// `[{ from, to, insert }]` with positions, as changes at the editor's offsets (UTF-16 units of
/// the text with each `\r\n` read as one unit, which [`apply`] reads).
fn offsets(doc: &Doc, changes: &Value) -> Result<Vec<Change>, String> {
    let list = changes.as_array().ok_or("changes must be a list")?;
    let lines = lines_named(doc, list);
    let place = |v: &Value| -> Result<usize, String> {
        let line = v["line"].as_u64().filter(|&l| l >= 1).ok_or("a position needs line (from 1)")?;
        let col = v["col"].as_u64().ok_or("a position needs col")?;
        let (at, len) = usize::try_from(line)
            .ok()
            .and_then(|n| lines.get(&n))
            .ok_or_else(|| format!("line {line} is past the end of the file"))?;
        let col = usize::try_from(col).map_err(|_| format!("col {col} is too large"))?;
        if col > *len {
            return Err(format!("col {col} is past the end of line {line}"));
        }
        Ok(at + col)
    };
    let mut out: Vec<Change> = Vec::with_capacity(list.len());
    for c in list {
        let (from, to) = (place(&c["from"])?, place(&c["to"])?);
        let insert = c["insert"].as_str().ok_or("a change needs insert")?.to_owned();
        if to < from || out.last().is_some_and(|last| from < last.to) {
            return Err("changes must be sorted and must not overlap".into());
        }
        out.push(Change { from, to, insert });
    }
    Ok(out)
}

/// The lines (from 1) the positions of `list` name, each with the offset of its start and its
/// length, in UTF-16 units; the empty line after a final line break is one. The file's lines are
/// walked, never listed (a file of empty lines has as many as it has bytes), and only to the last
/// one named.
fn lines_named(doc: &Doc, list: &[Value]) -> BTreeMap<usize, (usize, usize)> {
    let wanted: BTreeSet<usize> = list
        .iter()
        .flat_map(|c| [&c["from"], &c["to"]])
        .filter_map(|p| usize::try_from(p["line"].as_u64()?).ok())
        .collect();
    let mut found = BTreeMap::new();
    let Some(&last) = wanted.last() else { return found };
    let (mut n, mut start, mut ended) = (0, 0, true);
    for (body, end) in doc.lines().take(last) {
        n += 1;
        let len = body.encode_utf16().count();
        if wanted.contains(&n) {
            found.insert(n, (start, len));
        }
        start += len + usize::from(!end.is_empty());
        ended = !end.is_empty();
    }
    // Reached only when the file has fewer lines than `last`: the one after its final line break.
    if ended && wanted.contains(&(n + 1)) {
        found.insert(n + 1, (start, 0));
    }
    found
}
