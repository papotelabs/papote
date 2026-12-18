//! Jumps, references, hover, highlights and diagnostics.

use std::time::Instant;

use serde_json::{Value, json};

use super::position::{line_cols, place, spot_of, synced};
use super::{EDITOR_TIMEOUT, MAX_HIGHLIGHTS, MAX_TEXT};
use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Session};
use crate::tools;

/// Where the symbol at the place is defined, of its type, or implemented: `method` is the LSP
/// request.
pub(super) fn jump<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    method: &str,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let spot = spot_of(path, params)?;
    let request = place(session, host, &spot, params)?;
    let answer = session.request(method, request, EDITOR_TIMEOUT)?;
    Ok(tools::locations(&answer)
        .iter()
        .filter_map(|item| {
            let uri = item
                .get("uri")
                .or_else(|| item.get("targetUri"))?
                .as_str()?;
            let range = item
                .get("range")
                .or_else(|| item.get("targetSelectionRange"))?;
            let (path, external) = paths::place(session.root(), uri);
            // Files opens workspace files only, for now.
            if external {
                return None;
            }
            let line = range.pointer("/start/line")?.as_u64()?.checked_add(1)?;
            let col = range.pointer("/start/character")?.as_u64()?;
            Some(json!({ "path": path, "line": line, "col": col }))
        })
        // The server is untrusted: as many places as the agent's tools give, no more.
        .take(tools::MAX_PLACES)
        .collect())
}

/// Every use of the symbol at the place, its declaration included, sorted by path then line, each
/// with its line's text (at most 200 characters).
pub(super) fn references<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let spot = spot_of(path, params)?;
    let mut request = place(session, host, &spot, params)?;
    request["context"] = json!({ "includeDeclaration": true });
    let answer = session.request("textDocument/references", request, EDITOR_TIMEOUT)?;
    let mut lines = tools::Lines::default();
    // The server is untrusted: the places outside the workspace are left out and the rest
    // capped before any file is read for their lines.
    let root = session.root().to_owned();
    let mut items: Vec<Value> = tools::locations(&answer)
        .iter()
        .filter(|item| in_workspace(&root, item))
        .take(tools::MAX_PLACES)
        .filter_map(|item| tools::location(session, host, &mut lines, item))
        .map(|mut item| {
            if let Some(text) = item.get("text").and_then(Value::as_str) {
                item["text"] = json!(text.chars().take(MAX_TEXT).collect::<String>());
            }
            item
        })
        .collect();
    let key = |item: &Value| {
        (
            item["path"].as_str().unwrap_or_default().to_owned(),
            item["line"].as_u64(),
            item["col"].as_u64(),
        )
    };
    items.sort_by_key(key);
    Ok(items)
}

/// Whether the location `item` names a file inside the workspace folder `root`.
pub(super) fn in_workspace(root: &str, item: &Value) -> bool {
    item.get("uri")
        .or_else(|| item.get("targetUri"))
        .and_then(Value::as_str)
        .is_some_and(|uri| !paths::place(root, uri).1)
}

pub(super) fn hover<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let spot = spot_of(path, params)?;
    let request = place(session, host, &spot, params)?;
    let answer = session.request("textDocument/hover", request, EDITOR_TIMEOUT)?;
    let markdown = answer
        .get("contents")
        .map(tools::hover_markdown)
        .unwrap_or_default();
    if markdown.is_empty() {
        return Ok(Vec::new());
    }
    let mut item = json!({ "markdown": markdown });
    if let Some(range) = answer.get("range").and_then(line_cols) {
        item["range"] = range;
    }
    Ok(vec![item])
}
/// `textDocument/documentHighlight` at the place: the other uses of the symbol there, each
/// `{ from, to, kind }` (`text`, `read` or `write`).
pub(super) fn highlights<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let spot = spot_of(path, params)?;
    let request = place(session, host, &spot, params)?;
    let answer = session.request("textDocument/documentHighlight", request, EDITOR_TIMEOUT)?;
    Ok(answer
        .as_array()
        .into_iter()
        .flatten()
        .take(MAX_HIGHLIGHTS)
        .filter_map(|h| {
            let range = line_cols(h.get("range")?)?;
            let kind = match h.get("kind").and_then(Value::as_u64) {
                Some(2) => "read",
                Some(3) => "write",
                _ => "text",
            };
            Some(json!({ "from": range["from"], "to": range["to"], "kind": kind }))
        })
        .collect())
}
pub(super) fn diagnostics<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let uri = synced(session, host, path, params)?;
    // The unsaved text: the list must be for it, so wait for the server to publish one (a
    // list for the text before the change is not the answer; an editor that waits keeps its marks).
    let deadline = Instant::now() + EDITOR_TIMEOUT;
    while !session.diagnosed(&uri) {
        if params.pointer("/args/text").is_none_or(Value::is_null) {
            break;
        }
        if Instant::now() >= deadline {
            return Err(Failure::Busy);
        }
        session.pump(100);
        if let Some(why) = session.ended() {
            return Err(Failure::Ended(why.to_owned()));
        }
    }
    session.pump(0);
    let items = session.diagnostics().get(&uri).cloned().unwrap_or_default();
    Ok(items
        .iter()
        .filter_map(|item| {
            let range = line_cols(item.get("range")?)?;
            let mut answer = json!({
                "from": range["from"],
                "to": range["to"],
                "severity": tools::severity_name(item.get("severity").and_then(Value::as_u64)),
                "message": item.get("message").and_then(Value::as_str).unwrap_or_default(),
                "source": item.get("source").and_then(Value::as_str).unwrap_or(S::NAME),
            });
            if let Some(code) = S::code_of(item) {
                answer["code"] = json!(code);
            }
            Some(answer)
        })
        .collect())
}
