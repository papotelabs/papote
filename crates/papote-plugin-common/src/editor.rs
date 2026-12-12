//! What a plugin gives Files' editor through its slots (wiki: Code editor widget, Extension
//! points): `files.editor.definition`, `.typeDefinition`, `.implementation`, `.references`,
//! `files.editor.hover` and `files.editor.diagnostics`. The core calls a handler with
//! `{ workspace, slot, args }`; `args` holds `path`, `version`, `rev` and, for a place,
//! `position` (`line` from 1, `col` from 0 in UTF-16 units). Each answers `{ items, rev }`. It
//! reads the saved file.
//!
//! The editor never waits long: a busy server answers no item rather than an error.

use std::time::Duration;

use serde_json::{Value, json};

use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Session};
use crate::tools::{self, Spot};

/// The longest wait for an editor's question: the person is looking at the screen.
pub const EDITOR_TIMEOUT: Duration = Duration::from_secs(3);

/// The handlers the manifest names.
pub const HANDLERS: [&str; 6] = [
    "definition",
    "typeDefinition",
    "implementation",
    "references",
    "hover",
    "diagnostics",
];

/// The longest line text a reference carries.
const MAX_TEXT: usize = 200;

/// The file an editor call is about, when the server `S` handles it ([`Server::is_source`]).
pub fn source_path<S: Server>(params: &Value) -> Result<Option<String>, String> {
    let path = params
        .pointer("/args/path")
        .and_then(Value::as_str)
        .ok_or("args.path is required")?;
    let path = paths::checked(path)?;
    Ok(S::is_source(&path).then_some(path))
}

/// `{ items: [], rev }`: nothing to say.
pub fn none(params: &Value) -> Value {
    json!({ "items": [], "rev": params.pointer("/args/rev") })
}

/// Answers handler `method` about the source file `path`.
pub fn call<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    method: &str,
    path: &str,
    params: &Value,
) -> Result<Value, String> {
    let items = match method {
        "definition" => jump(session, host, "textDocument/definition", path, params),
        "typeDefinition" => jump(session, host, "textDocument/typeDefinition", path, params),
        "implementation" => jump(session, host, "textDocument/implementation", path, params),
        "references" => references(session, host, path, params),
        "hover" => hover(session, host, path, params),
        "diagnostics" => diagnostics(session, host, path),
        _ => return Err(format!("no handler {method}")),
    };
    match items {
        Ok(items) => Ok(json!({ "items": items, "rev": params.pointer("/args/rev") })),
        Err(Failure::Busy) => Ok(none(params)),
        Err(failure) => Err(failure.message::<S>()),
    }
}

fn spot_of(path: &str, params: &Value) -> Result<Spot, Failure> {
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

/// Where the symbol at the place is defined, of its type, or implemented: `method` is the LSP
/// request.
fn jump<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    method: &str,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let spot = spot_of(path, params)?;
    let request = tools::position_params(session, host, &spot)?;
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
fn references<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let spot = spot_of(path, params)?;
    let mut request = tools::position_params(session, host, &spot)?;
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
fn in_workspace(root: &str, item: &Value) -> bool {
    item.get("uri")
        .or_else(|| item.get("targetUri"))
        .and_then(Value::as_str)
        .is_some_and(|uri| !paths::place(root, uri).1)
}

fn hover<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let spot = spot_of(path, params)?;
    let request = tools::position_params(session, host, &spot)?;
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

/// An LSP range as the editor's `{ from, to }`, lines from 1.
fn line_cols(range: &Value) -> Option<Value> {
    let at = |pointer: &str| range.pointer(pointer).and_then(Value::as_u64);
    Some(json!({
        "from": { "line": at("/start/line")?.checked_add(1)?, "col": at("/start/character")? },
        "to": { "line": at("/end/line")?.checked_add(1)?, "col": at("/end/character")? },
    }))
}

fn diagnostics<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
) -> Result<Vec<Value>, Failure> {
    let uri = session.sync(host, path)?;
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
