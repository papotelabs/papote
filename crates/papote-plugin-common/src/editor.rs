//! What a plugin gives Files' editor through its slots (wiki: Code editor widget, Extension
//! points): `files.editor.definition`, `.typeDefinition`, `.implementation`, `.references`,
//! `files.editor.hover`, `.diagnostics`, `.completion` and `.signature`. The core calls a handler
//! with `{ workspace, slot, args }`; `args` holds `path`, `version`, `rev` and, for a place,
//! `position` (`line` from 1, `col` from 0 in UTF-16 units; `trigger` too, for completion and
//! signature). Each answers `{ items, rev }` (completion adds `incomplete`, signature
//! `activeSignature`). It reads the saved file, or, for a live call (`args.text`, the unsaved
//! text), tells the server that text first; live diagnostics then wait for the server's list for it.
//!
//! The editor never waits long: a busy server answers no item rather than an error.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Session};
use crate::tools::{self, Spot};

/// The longest wait for an editor's question: the person is looking at the screen.
pub const EDITOR_TIMEOUT: Duration = Duration::from_secs(3);

/// The handlers the manifest names.
pub const HANDLERS: [&str; 17] = [
    "definition",
    "typeDefinition",
    "implementation",
    "references",
    "hover",
    "diagnostics",
    "completion",
    "signature",
    "rename",
    "actions",
    "symbols",
    "highlights",
    "workspaceSymbols",
    "format",
    "inlayHints",
    "folding",
    "formatOnSave",
];

/// The one handler that is about no file (`files.symbols`: `args { query, limit? }`).
pub const WORKSPACE_SYMBOLS: &str = "workspaceSymbols";

/// The save chain's handler (`files.save.transform`): `args { path, text, .. }` in, the same
/// object with the formatted `text` out. It never fails: the text comes back as it was.
pub const FORMAT_ON_SAVE: &str = "formatOnSave";

/// The longest wait for a format on save (the save is waiting, the chain's call has 10 s).
const FORMAT_SAVE_TIMEOUT: Duration = Duration::from_secs(5);
/// The text changes of one `format`, the inlay hints and the folding ranges one answer carries
/// at most.
const MAX_FORMAT_EDITS: usize = 5000;
const MAX_HINTS: usize = 5000;
const MAX_FOLDS: usize = 5000;

/// The longest wait for a workspace symbol search (the slot call has 10 s).
const WORKSPACE_TIMEOUT: Duration = Duration::from_secs(5);
/// The workspace symbols one answer lists by default, and at most.
const DEFAULT_SYMBOLS: u64 = 100;
const MAX_WORKSPACE_SYMBOLS: u64 = 500;
/// The symbols of one file's outline, and its deepest nesting, one answer carries at most.
const MAX_SYMBOLS: usize = 5000;
const MAX_DEPTH: usize = 32;
/// The marks one answer of `highlights` carries at most.
const MAX_HIGHLIGHTS: usize = 2000;

/// The most files, and changes in one file, a rename or an action lists: more is cut, and the
/// answer says it is partial.
const MAX_EDIT_FILES: usize = 200;
const MAX_FILE_CHANGES: usize = 5000;
/// The code actions one answer lists at most, and the server's the editor looks at.
const MAX_ACTIONS: usize = 50;
const MAX_CANDIDATES: usize = 100;
/// The time `actions` has in all (the call has 10 s), resolving included.
const ACTIONS_BUDGET: Duration = Duration::from_secs(9);

/// The completion items one answer lists at most.
pub const MAX_COMPLETIONS: usize = 200;
/// The signatures, and the parameters of each, one answer lists at most.
const MAX_SIGNATURES: usize = 20;
const MAX_PARAMETERS: usize = 100;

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
    let answer = match method {
        "completion" => completion(session, host, path, params),
        "signature" => signature(session, host, path, params),
        "rename" => rename(session, host, path, params),
        "actions" => actions(session, host, path, params),
        FORMAT_ON_SAVE => Ok(format_on_save(session, host, path, params)),
        _ => {
            let items = match method {
                "definition" => jump(session, host, "textDocument/definition", path, params),
                "typeDefinition" => {
                    jump(session, host, "textDocument/typeDefinition", path, params)
                }
                "implementation" => {
                    jump(session, host, "textDocument/implementation", path, params)
                }
                "references" => references(session, host, path, params),
                "hover" => hover(session, host, path, params),
                "diagnostics" => diagnostics(session, host, path, params),
                "symbols" => symbols(session, host, path, params),
                "highlights" => highlights(session, host, path, params),
                "format" => format(session, host, path, params),
                "inlayHints" => inlay_hints(session, host, path, params),
                "folding" => folding(session, host, path, params),
                _ => return Err(format!("no handler {method}")),
            };
            items.map(|items| json!({ "items": items, "rev": params.pointer("/args/rev") }))
        }
    };
    match answer {
        Ok(answer) => Ok(answer),
        Err(Failure::Busy) => Ok(none(params)),
        Err(failure) => Err(failure.message::<S>()),
    }
}

/// The `textDocument/*Position` params of a spot, after telling the server the file's text: the
/// unsaved `args.text` of a live call, else the file on disk.
fn place<S: Server>(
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
fn synced<S: Server>(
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
fn references<S: Server>(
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

/// An LSP range as the editor's `{ from, to }`, lines from 1.
fn line_cols(range: &Value) -> Option<Value> {
    let at = |pointer: &str| range.pointer(pointer).and_then(Value::as_u64);
    Some(json!({
        "from": { "line": at("/start/line")?.checked_add(1)?, "col": at("/start/character")? },
        "to": { "line": at("/end/line")?.checked_add(1)?, "col": at("/end/character")? },
    }))
}

/// The editor's `trigger` (the character typed), when given.
fn trigger_of(params: &Value) -> Option<&str> {
    params
        .pointer("/args/trigger")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
}

/// LSP `MarkupContent` or a plain string, as Markdown text.
fn markup(value: Option<&Value>) -> Option<String> {
    let text = match value? {
        Value::String(text) => text.as_str(),
        other => other.get("value")?.as_str()?,
    };
    (!text.is_empty()).then(|| text.to_owned())
}

/// The editor's kind name for an LSP `CompletionItemKind`.
fn completion_kind(kind: u64) -> Option<&'static str> {
    Some(match kind {
        1 | 17..=19 | 23 => "text",
        2 => "method",
        3 | 4 => "function",
        5 => "field",
        6 => "variable",
        7 | 22 => "class",
        8 => "interface",
        9 => "module",
        10 => "property",
        11 | 12 | 16 | 21 => "constant",
        13 => "enum",
        14 | 24 => "keyword",
        15 => "snippet",
        20 => "enumMember",
        25 => "type",
        _ => return None,
    })
}

/// One LSP `CompletionItem` as the editor's item; `None` when it has no label.
fn completion_item(item: &Value) -> Option<Value> {
    let label = item.get("label")?.as_str()?;
    let mut out = json!({ "label": label });
    if let Some(kind) = item
        .get("kind")
        .and_then(Value::as_u64)
        .and_then(completion_kind)
    {
        out["kind"] = json!(kind);
    }
    let detail = item
        .get("detail")
        .and_then(Value::as_str)
        .filter(|d| !d.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            let details = item.get("labelDetails")?;
            let part = |key: &str| details.get(key).and_then(Value::as_str).unwrap_or_default();
            let joined = format!("{}{}", part("detail"), part("description"));
            (!joined.trim().is_empty()).then_some(joined)
        });
    if let Some(detail) = detail {
        out["detail"] = json!(detail);
    }
    if let Some(doc) = markup(item.get("documentation")) {
        out["documentation"] = json!(doc);
    }
    if let Some(edit) = item.get("textEdit").filter(|e| e.get("newText").is_some()) {
        if let Some(text) = edit.get("newText").and_then(Value::as_str) {
            out["insertText"] = json!(text);
        }
        // An edit with `insert` and `replace` ranges: the insert one (replace is not announced).
        let range = edit.get("range").or_else(|| edit.get("insert"));
        if let Some(range) = range.and_then(line_cols) {
            out["range"] = range;
        }
    } else if let Some(text) = item.get("insertText").and_then(Value::as_str) {
        out["insertText"] = json!(text);
    }
    if item.get("insertTextFormat").and_then(Value::as_u64) == Some(2) {
        out["snippet"] = json!(true);
    }
    for (from, to) in [("filterText", "filterText"), ("sortText", "sortText")] {
        if let Some(text) = item.get(from).and_then(Value::as_str) {
            out[to] = json!(text);
        }
    }
    Some(out)
}

/// `textDocument/completion` at the place: at most [`MAX_COMPLETIONS`] items by the server's
/// order; `incomplete` when the server says so or the list was cut.
fn completion<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Value, Failure> {
    let spot = spot_of(path, params)?;
    let mut request = place(session, host, &spot, params)?;
    request["context"] = match trigger_of(params) {
        Some(t) => json!({ "triggerKind": 2, "triggerCharacter": t }),
        None => json!({ "triggerKind": 1 }),
    };
    let answer = session.request("textDocument/completion", request, EDITOR_TIMEOUT)?;
    let (list, mut incomplete) = match &answer {
        Value::Array(list) => (list.as_slice(), false),
        Value::Object(_) => (
            answer
                .get("items")
                .and_then(Value::as_array)
                .map(Vec::as_slice)
                .unwrap_or_default(),
            answer.get("isIncomplete").and_then(Value::as_bool) == Some(true),
        ),
        _ => (&[][..], false),
    };
    let mut sorted: Vec<&Value> = list.iter().collect();
    if sorted.len() > MAX_COMPLETIONS {
        incomplete = true;
        let key = |item: &&Value| {
            item.get("sortText")
                .or_else(|| item.get("label"))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        sorted.sort_by_cached_key(key);
    }
    let items: Vec<Value> = sorted
        .into_iter()
        .filter_map(completion_item)
        .take(MAX_COMPLETIONS)
        .collect();
    let mut out = json!({ "items": items, "rev": params.pointer("/args/rev") });
    if incomplete {
        out["incomplete"] = json!(true);
    }
    Ok(out)
}

/// One LSP `SignatureInformation` as the editor's item; `None` when it has no label.
fn signature_item(info: &Value, active_parameter: Option<u64>) -> Option<Value> {
    let label = info.get("label")?.as_str()?;
    let mut out = json!({ "label": label });
    if let Some(doc) = markup(info.get("documentation")) {
        out["documentation"] = json!(doc);
    }
    let parameters: Vec<Value> = info
        .get("parameters")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_PARAMETERS)
        .map(|p| {
            let label = match p.get("label") {
                Some(Value::String(text)) => json!(text),
                Some(Value::Array(range)) if range.len() == 2 => json!(range),
                _ => json!(""),
            };
            let mut param = json!({ "label": label });
            if let Some(doc) = markup(p.get("documentation")) {
                param["documentation"] = json!(doc);
            }
            param
        })
        .collect();
    if !parameters.is_empty() {
        out["parameters"] = json!(parameters);
    }
    let active = info
        .get("activeParameter")
        .and_then(Value::as_u64)
        .or(active_parameter);
    if let Some(active) = active {
        out["activeParameter"] = json!(active);
    }
    Some(out)
}

/// `textDocument/signatureHelp` at the place, with the typed character as the trigger.
fn signature<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Value, Failure> {
    let spot = spot_of(path, params)?;
    let mut request = place(session, host, &spot, params)?;
    request["context"] = match trigger_of(params) {
        Some(t) => {
            json!({ "triggerKind": 2, "triggerCharacter": t, "isRetrigger": false })
        }
        None => json!({ "triggerKind": 1, "isRetrigger": false }),
    };
    let answer = session.request("textDocument/signatureHelp", request, EDITOR_TIMEOUT)?;
    let top = answer.get("activeParameter").and_then(Value::as_u64);
    let items: Vec<Value> = answer
        .get("signatures")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MAX_SIGNATURES)
        .filter_map(|info| signature_item(info, top))
        .collect();
    let mut out = json!({ "items": items, "rev": params.pointer("/args/rev") });
    if let Some(active) = answer.get("activeSignature").and_then(Value::as_u64) {
        out["activeSignature"] = json!(active);
    }
    Ok(out)
}

/// A `FileEdit` list from an LSP `WorkspaceEdit`, and whether it is partial: an edit that
/// creates, renames or deletes a file, one outside the workspace, one that overlaps another or
/// is malformed, and what is over the caps, is left out. `documentChanges` is read when the
/// server gives it, else `changes`; the changes of a file are sorted.
fn workspace_edit(root: &str, edit: &Value) -> (Vec<Value>, bool) {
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

/// The text a call is about: the unsaved `args.text` of a live call, else the file on disk.
fn text_of(host: &dyn Host, path: &str, params: &Value) -> Result<String, Failure> {
    match params.pointer("/args/text") {
        Some(Value::String(text)) => Ok(text.clone()),
        _ => host.read(path).map_err(Failure::Error),
    }
}

/// The byte offset in `line` of the UTF-16 column `col`, when it falls on a character.
fn byte_at(line: &str, col: u64) -> Option<usize> {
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
fn line_of(text: &str, n: u64) -> Option<&str> {
    let n = usize::try_from(n).ok()?;
    text.split('\n')
        .nth(n)
        .map(|l| l.strip_suffix('\r').unwrap_or(l))
}

/// The renameable item for the word at the spot: `{ range, placeholder }`.
fn word_at<S: Server>(text: &str, spot: &Spot) -> Option<Value> {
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
fn unsupported(why: &str) -> bool {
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
fn prepared<S: Server>(answer: &Value, text: &str, spot: &Spot) -> Option<Value> {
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
fn rename<S: Server>(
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
fn range_of(path: &str, params: &Value) -> Result<Value, Failure> {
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
fn touches(diagnostic: &Value, range: &Value) -> bool {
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
fn actions<S: Server>(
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

/// The editor's name for an LSP `SymbolKind` (the contract's `SymbolKind`).
fn symbol_kind(kind: &Value) -> Option<&'static str> {
    const NAMES: [&str; 26] = [
        "file",
        "module",
        "namespace",
        "package",
        "class",
        "method",
        "property",
        "field",
        "constructor",
        "enum",
        "interface",
        "function",
        "variable",
        "constant",
        "string",
        "number",
        "boolean",
        "array",
        "object",
        "key",
        "null",
        "enumMember",
        "struct",
        "event",
        "operator",
        "typeParameter",
    ];
    let n = usize::try_from(kind.as_u64()?).ok()?;
    NAMES.get(n.checked_sub(1)?).copied()
}

/// An LSP `DocumentSymbol` (`depth` deep, `budget` symbols left to give) as the editor's item.
fn document_symbol(symbol: &Value, depth: usize, budget: &mut usize) -> Option<Value> {
    let name = symbol.get("name").and_then(Value::as_str)?;
    let kind = symbol_kind(symbol.get("kind")?)?;
    let range = line_cols(symbol.get("range")?)?;
    let selection = symbol
        .get("selectionRange")
        .and_then(line_cols)
        .unwrap_or_else(|| range.clone());
    if *budget == 0 {
        return None;
    }
    *budget -= 1;
    let mut out = json!({ "name": name, "kind": kind, "range": range, "selection": selection });
    if let Some(detail) = symbol
        .get("detail")
        .and_then(Value::as_str)
        .filter(|d| !d.is_empty())
    {
        out["detail"] = json!(detail);
    }
    if depth < MAX_DEPTH {
        let children: Vec<Value> = symbol
            .get("children")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(|child| document_symbol(child, depth + 1, budget))
            .collect();
        if !children.is_empty() {
            out["children"] = json!(children);
        }
    }
    Some(out)
}

/// A symbol of a flat `SymbolInformation` answer, with where it starts and ends, being nested.
struct Flat {
    value: Value,
    start: (u64, u64),
    end: (u64, u64),
    children: Vec<Flat>,
}

impl Flat {
    fn into_value(self) -> Value {
        let mut value = self.value;
        if !self.children.is_empty() {
            let children: Vec<Value> = self.children.into_iter().map(Flat::into_value).collect();
            value["children"] = json!(children);
        }
        value
    }
}

/// The `(line, character)` of `range`'s `start` or `end`.
fn range_end(range: &Value, which: &str) -> Option<(u64, u64)> {
    Some((
        range.pointer(&format!("/{which}/line"))?.as_u64()?,
        range.pointer(&format!("/{which}/character"))?.as_u64()?,
    ))
}

/// A flat `SymbolInformation[]` nested by range containment: a symbol inside another's range is
/// its child; the others stay at the top, in the order of their position.
fn nest_symbols(list: &[Value]) -> Vec<Value> {
    let mut flat: Vec<Flat> = list
        .iter()
        .take(MAX_SYMBOLS)
        .filter_map(|s| {
            let range = s.pointer("/location/range")?;
            let shown = line_cols(range)?;
            let mut value = json!({
                "name": s.get("name")?.as_str()?,
                "kind": symbol_kind(s.get("kind")?)?,
                "range": shown,
                "selection": shown,
            });
            if let Some(container) = s
                .get("containerName")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
            {
                value["detail"] = json!(container);
            }
            Some(Flat {
                value,
                start: range_end(range, "start")?,
                end: range_end(range, "end")?,
                children: Vec::new(),
            })
        })
        .collect();
    // Containers first: by start, the larger range before the smaller one it holds.
    flat.sort_by_key(|f| (f.start, std::cmp::Reverse(f.end)));
    let mut roots: Vec<Flat> = Vec::new();
    let mut stack: Vec<Flat> = Vec::new();
    let close = |stack: &mut Vec<Flat>, roots: &mut Vec<Flat>| {
        if let Some(done) = stack.pop() {
            match stack.last_mut() {
                Some(parent) => parent.children.push(done),
                None => roots.push(done),
            }
        }
    };
    for symbol in flat {
        while stack
            .last()
            .is_some_and(|top| !(top.start <= symbol.start && symbol.end <= top.end))
        {
            close(&mut stack, &mut roots);
        }
        if stack.len() >= MAX_DEPTH {
            continue;
        }
        stack.push(symbol);
    }
    while !stack.is_empty() {
        close(&mut stack, &mut roots);
    }
    roots.into_iter().map(Flat::into_value).collect()
}

/// `textDocument/documentSymbol`: the file's symbols, nested. A server answering the flat
/// `SymbolInformation[]` form has it nested by range containment.
fn symbols<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    params: &Value,
) -> Result<Vec<Value>, Failure> {
    let uri = synced(session, host, path, params)?;
    let request = json!({ "textDocument": { "uri": uri } });
    let answer = session.request("textDocument/documentSymbol", request, EDITOR_TIMEOUT)?;
    let list = answer.as_array().map_or(&[][..], Vec::as_slice);
    if list.iter().any(|s| s.get("location").is_some()) {
        return Ok(nest_symbols(list));
    }
    let mut budget = MAX_SYMBOLS;
    Ok(list
        .iter()
        .filter_map(|s| document_symbol(s, 1, &mut budget))
        .collect())
}

/// `textDocument/documentHighlight` at the place: the other uses of the symbol there, each
/// `{ from, to, kind }` (`text`, `read` or `write`).
fn highlights<S: Server>(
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

/// An LSP text edit: `((line, col), (line, col), newText)`, lines from 0.
type TextEdit = ((u64, u64), (u64, u64), String);

/// The `FormattingOptions` of a `format` call: `args.options { tabSize, insertSpaces }` (4 and
/// spaces when not given).
fn formatting_options(params: &Value) -> Value {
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
fn text_edits(answer: &Value, max: usize) -> Vec<TextEdit> {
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
fn format<S: Server>(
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
fn apply_edits(text: &str, edits: &[TextEdit]) -> Option<String> {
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
fn format_on_save<S: Server>(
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
fn hint_label(label: &Value) -> Option<String> {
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
fn inlay_hints<S: Server>(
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
fn folding<S: Server>(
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

/// `workspace/symbol`: `args { query, limit? }` (limit 100 by default, 500 at most) as
/// `{ items: [{ name, kind, path, line, col, container? }] }`; symbols outside the workspace and
/// those with no place are left out. A busy server answers no item.
pub fn workspace_symbols<S: Server>(
    session: &mut Session<S>,
    params: &Value,
) -> Result<Value, String> {
    let query = params
        .pointer("/args/query")
        .and_then(Value::as_str)
        .ok_or("args.query is required")?;
    let limit = match params.pointer("/args/limit") {
        None | Some(Value::Null) => DEFAULT_SYMBOLS,
        Some(l) => match l.as_u64() {
            Some(n) if n >= 1 => n.min(MAX_WORKSPACE_SYMBOLS),
            _ => return Err("args.limit must be a whole number from 1".to_owned()),
        },
    };
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let answer = match session.request(
        "workspace/symbol",
        json!({ "query": query }),
        WORKSPACE_TIMEOUT,
    ) {
        Ok(answer) => answer,
        Err(Failure::Busy) => return Ok(json!({ "items": [] })),
        Err(failure) => return Err(failure.message::<S>()),
    };
    let root = session.root().to_owned();
    let items: Vec<Value> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| {
            let uri = s.pointer("/location/uri")?.as_str()?;
            let (path, external) = paths::place(&root, uri);
            if external {
                return None;
            }
            let line = s
                .pointer("/location/range/start/line")?
                .as_u64()?
                .checked_add(1)?;
            let col = s.pointer("/location/range/start/character")?.as_u64()?;
            let mut item = json!({
                "name": s.get("name")?.as_str()?,
                "kind": symbol_kind(s.get("kind")?)?,
                "path": path,
                "line": line,
                "col": col,
            });
            if let Some(container) = s
                .get("containerName")
                .and_then(Value::as_str)
                .filter(|c| !c.is_empty())
            {
                item["container"] = json!(container);
            }
            Some(item)
        })
        .take(limit)
        .collect();
    Ok(json!({ "items": items }))
}

fn diagnostics<S: Server>(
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
