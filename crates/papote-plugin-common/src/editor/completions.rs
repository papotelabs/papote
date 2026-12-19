//! Completion and signature help.

use serde_json::{Value, json};

use super::position::{line_cols, markup, place, spot_of, trigger_of};
use super::{EDITOR_TIMEOUT, MAX_COMPLETIONS, MAX_PARAMETERS, MAX_SIGNATURES};
use crate::host::Host;
use crate::server::Server;
use crate::session::{Failure, Session};

/// The editor's kind name for an LSP `CompletionItemKind`.
pub(super) fn completion_kind(kind: u64) -> Option<&'static str> {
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
pub(super) fn completion_item(item: &Value) -> Option<Value> {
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
pub(super) fn completion<S: Server>(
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
pub(super) fn signature_item(info: &Value, active_parameter: Option<u64>) -> Option<Value> {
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
pub(super) fn signature<S: Server>(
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
