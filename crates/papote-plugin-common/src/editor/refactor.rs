//! Rename and code actions: the workspace edits a server answers.

use std::collections::BTreeMap;
use std::time::Instant;

use serde_json::{Value, json};

use super::position::{byte_at, line_cols, line_of, place, spot_of, synced, text_of};
use super::{
    ACTIONS_BUDGET, EDITOR_TIMEOUT, MAX_ACTIONS, MAX_CANDIDATES, MAX_EDIT_FILES, MAX_FILE_CHANGES,
};
use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Session};
use crate::tools::Spot;

/// A `FileEdit` list from an LSP `WorkspaceEdit`, and whether it is partial: an edit that
/// creates, renames or deletes a file, one outside the workspace, one that overlaps another or
/// is malformed, and what is over the caps, is left out. `documentChanges` is read when the
/// server gives it, else `changes`; the changes of a file are sorted.
pub(super) fn workspace_edit(root: &str, edit: &Value) -> (Vec<Value>, bool) {
    type Change = ((u64, u64), (u64, u64), String);
    let mut partial = false;
    let mut by_path: BTreeMap<String, Vec<Change>> = BTreeMap::new();
    let mut add = |uri: &str, edits: &Value, partial: &mut bool| {
        let (path, external) = paths::place(root, uri);
        let Some(list) = edits.as_array().filter(|_| !external) else {
            *partial = true;
            return;
        };
        for e in list {
            let at = |p: &str| e.pointer(p).and_then(Value::as_u64);
            match (
                at("/range/start/line"),
                at("/range/start/character"),
                at("/range/end/line"),
                at("/range/end/character"),
                e.get("newText").and_then(Value::as_str),
            ) {
                (Some(a), Some(b), Some(c), Some(d), Some(text)) => by_path
                    .entry(path.clone())
                    .or_default()
                    .push(((a, b), (c, d), text.to_owned())),
                _ => *partial = true,
            }
        }
    };
    if let Some(list) = edit.get("documentChanges").and_then(Value::as_array) {
        for item in list {
            match (
                item.pointer("/textDocument/uri").and_then(Value::as_str),
                item.get("edits"),
            ) {
                (Some(uri), Some(edits)) => add(uri, edits, &mut partial),
                // A created, renamed or deleted file.
                _ => partial = true,
            }
        }
    } else if let Some(map) = edit.get("changes").and_then(Value::as_object) {
        for (uri, edits) in map {
            add(uri, edits, &mut partial);
        }
    }
    let mut files = Vec::new();
    for (path, mut list) in by_path {
        list.sort_by_key(|c| (c.0, c.1));
        let mut changes: Vec<Value> = Vec::new();
        let mut last_end = (0, 0);
        for (from, to, text) in list {
            if (!changes.is_empty() && from < last_end) || changes.len() >= MAX_FILE_CHANGES {
                partial = true;
                continue;
            }
            last_end = to;
            changes.push(json!({
                "from": { "line": from.0 + 1, "col": from.1 },
                "to": { "line": to.0 + 1, "col": to.1 },
                "insert": text,
            }));
        }
        if changes.is_empty() {
            continue;
        }
        if files.len() >= MAX_EDIT_FILES {
            partial = true;
            break;
        }
        files.push(json!({ "path": path, "changes": changes }));
    }
    (files, partial)
}
/// The renameable item for the word at the spot: `{ range, placeholder }`.
pub(super) fn word_at<S: Server>(text: &str, spot: &Spot) -> Option<Value> {
    let line = line_of(text, u64::from(spot.line) - 1)?;
    let at = byte_at(line, u64::from(spot.col))?;
    let start = line[..at]
        .char_indices()
        .rev()
        .take_while(|(_, c)| S::is_ident(*c))
        .last()
        .map_or(at, |(i, _)| i);
    let end = line[at..]
        .char_indices()
        .find(|(_, c)| !S::is_ident(*c))
        .map_or(line.len(), |(i, _)| at + i);
    if start == end {
        return None;
    }
    let col = |byte: usize| paths::utf16_col(line, byte);
    Some(json!({
        "range": {
            "from": { "line": spot.line, "col": col(start) },
            "to": { "line": spot.line, "col": col(end) },
        },
        "placeholder": &line[start..end],
    }))
}

/// Whether a server's error says it has no such request (a server without rename support).
pub(super) fn unsupported(why: &str) -> bool {
    let why = why.to_ascii_lowercase();
    [
        "method not found",
        "unhandled",
        "unknown",
        "not supported",
        "unsupported",
    ]
    .iter()
    .any(|m| why.contains(m))
}

/// The item `textDocument/prepareRename` answered, as `{ range, placeholder }`.
pub(super) fn prepared<S: Server>(answer: &Value, text: &str, spot: &Spot) -> Option<Value> {
    if answer.is_null() {
        return None;
    }
    if answer.get("defaultBehavior").and_then(Value::as_bool) == Some(true) {
        return word_at::<S>(text, spot);
    }
    let range = answer.get("range").unwrap_or(answer);
    let editor_range = line_cols(range)?;
    let placeholder = match answer.get("placeholder").and_then(Value::as_str) {
        Some(p) => p.to_owned(),
        None => {
            let at = |p: &str| range.pointer(p).and_then(Value::as_u64);
            let line = line_of(text, at("/start/line")?)?;
            if at("/start/line")? != at("/end/line")? {
                return None;
            }
            line.get(
                byte_at(line, at("/start/character")?)?..byte_at(line, at("/end/character")?)?,
            )?
            .to_owned()
        }
    };
    Some(json!({ "range": editor_range, "placeholder": placeholder }))
}

/// `textDocument/prepareRename` at the place (the word there when the server has none), or, with
/// `args.newName`, `textDocument/rename`: the edits as `FileEdit`s, `partial` when some left out.
pub(super) fn rename<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Value, Failure> {
    let spot = spot_of(path, params)?;
    let mut request = place(session, host, &spot, params)?;
    let mut out = json!({ "items": [], "rev": params.pointer("/args/rev") });
    match params.pointer("/args/newName") {
        None | Some(Value::Null) => {
            let text = text_of(host, path, params)?;
            let item = match session.request("textDocument/prepareRename", request, EDITOR_TIMEOUT)
            {
                Ok(answer) => prepared::<S>(&answer, &text, &spot),
                Err(Failure::Error(why)) if unsupported(&why) => word_at::<S>(&text, &spot),
                // The server refuses a place it cannot rename.
                Err(Failure::Error(_)) => None,
                Err(other) => return Err(other),
            };
            out["items"] = json!(item.into_iter().collect::<Vec<_>>());
        }
        Some(Value::String(name)) if !name.trim().is_empty() => {
            request["newName"] = json!(name);
            let answer = session.request("textDocument/rename", request, EDITOR_TIMEOUT)?;
            let (edits, partial) = workspace_edit(session.root(), &answer);
            out["items"] = json!(edits);
            if partial {
                out["partial"] = json!(true);
            }
        }
        Some(_) => {
            return Err(Failure::Error(
                "args.newName must be a non-empty string".to_owned(),
            ));
        }
    }
    Ok(out)
}

/// An LSP range from the call's `args.range { from, to }` (lines from 1), else the cursor.
pub(super) fn range_of(path: &str, params: &Value) -> Result<Value, Failure> {
    let at = |base: &str| {
        let line = params.pointer(&format!("{base}/line"))?.as_u64()?;
        let col = params.pointer(&format!("{base}/col"))?.as_u64()?;
        Some(json!({ "line": line.checked_sub(1)?, "character": col }))
    };
    if params.pointer("/args/range").is_some() {
        return match (at("/args/range/from"), at("/args/range/to")) {
            (Some(start), Some(end)) => Ok(json!({ "start": start, "end": end })),
            _ => Err(Failure::Error(
                "args.range { from, to } must be positions { line, col }".to_owned(),
            )),
        };
    }
    let spot = spot_of(path, params)?;
    let cursor = json!({ "line": spot.line - 1, "character": spot.col });
    Ok(json!({ "start": cursor, "end": cursor }))
}

/// Whether the diagnostic's range touches the LSP range `range`.
pub(super) fn touches(diagnostic: &Value, range: &Value) -> bool {
    let at = |v: &Value, p: &str| {
        Some((
            v.pointer(&format!("{p}/line"))?.as_u64()?,
            v.pointer(&format!("{p}/character"))?.as_u64()?,
        ))
    };
    let (Some(ds), Some(de), Some(rs), Some(re)) = (
        diagnostic.get("range").and_then(|r| at(r, "/start")),
        diagnostic.get("range").and_then(|r| at(r, "/end")),
        at(range, "/start"),
        at(range, "/end"),
    ) else {
        return false;
    };
    ds <= re && de >= rs
}

/// `textDocument/codeAction` over the range, with the diagnostics the server published for it:
/// each action that is, or resolves (`codeAction/resolve`, within the time left) to, an edit
/// that is whole; the actions that only run a command, or whose edit is partial, are left out.
pub(super) fn actions<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Value, Failure> {
    let started = Instant::now();
    let uri = synced(session, host, path, params)?;
    let range = range_of(path, params)?;
    session.pump(0);
    let diagnostics: Vec<Value> = session
        .diagnostics()
        .get(&uri)
        .map(|list| {
            list.iter()
                .filter(|d| touches(d, &range))
                .cloned()
                .collect()
        })
        .unwrap_or_default();
    let mut context = json!({ "diagnostics": diagnostics, "triggerKind": 1 });
    if let Some(only) = params.pointer("/args/only").and_then(Value::as_str) {
        context["only"] = json!([only]);
    }
    let request = json!({ "textDocument": { "uri": uri }, "range": range, "context": context });
    let answer = session.request("textDocument/codeAction", request, EDITOR_TIMEOUT)?;
    let mut items = Vec::new();
    for action in answer.as_array().into_iter().flatten().take(MAX_CANDIDATES) {
        if items.len() >= MAX_ACTIONS {
            break;
        }
        let Some(title) = action.get("title").and_then(Value::as_str) else {
            continue;
        };
        // A bare command (`command` is its name), or an action the server disables.
        if action.get("command").is_some_and(Value::is_string) || action.get("disabled").is_some() {
            continue;
        }
        let edit = match action.get("edit").filter(|e| !e.is_null()) {
            Some(edit) => edit.clone(),
            None => {
                let left = ACTIONS_BUDGET.saturating_sub(started.elapsed());
                if left.is_zero() {
                    break;
                }
                match session.request(
                    "codeAction/resolve",
                    action.clone(),
                    left.min(EDITOR_TIMEOUT),
                ) {
                    Ok(resolved) => match resolved.get("edit").filter(|e| !e.is_null()) {
                        Some(edit) => edit.clone(),
                        None => continue,
                    },
                    Err(Failure::Ended(why)) => return Err(Failure::Ended(why)),
                    Err(_) => continue,
                }
            }
        };
        let (edits, partial) = workspace_edit(session.root(), &edit);
        if partial || edits.is_empty() {
            continue;
        }
        let mut item = json!({ "title": title, "edits": edits });
        if let Some(kind) = action.get("kind").and_then(Value::as_str) {
            item["kind"] = json!(kind);
        }
        if action.get("isPreferred").and_then(Value::as_bool) == Some(true) {
            item["preferred"] = json!(true);
        }
        if let Some(message) = action
            .pointer("/diagnostics/0/message")
            .and_then(Value::as_str)
        {
            item["diagnostic"] = json!(message);
        }
        items.push(item);
    }
    Ok(json!({ "items": items, "rev": params.pointer("/args/rev") }))
}
