//! Workspace symbols, Files' side (data slot `files.symbols`): the handler
//! `symbols.search { query, limit? }` asks the contributors of the slot through the core's
//! `slot.call` (one call, which ends within 10 s, inside the handler's 15) and answers one merged
//! list `{ items: [{ name, kind, path, line, col?, container? }], errors? }`. Plugins give data
//! only; Files checks every item, drops a bad one, and never fails because a contributor did.

use crate::extend::Slots;
use papote_plugin_sdk::Args;
use serde_json::{Map, Value, json};
use std::collections::HashSet;

/// The slot's full id.
pub const SLOT: &str = "files.symbols";
/// The limit when the caller gives none.
pub const DEFAULT_LIMIT: usize = 100;
/// The largest limit Files honours.
pub const MAX_LIMIT: usize = 500;
/// The longest query, in bytes.
const QUERY_MAX: usize = 500;
/// The longest name, container or path, in bytes.
const TEXT_MAX: usize = 4096;
/// `SymbolKind` of the contract: LSP's kinds as lowercase camel names.
pub const KINDS: [&str; 26] = [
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

/// One item as the view reads it, when it is valid: a non-empty `name`, a known `kind`, a
/// workspace-relative `/` path with no `..`, a `line` from 1, an optional `col` from 0 and an
/// optional `container`.
pub fn validate(item: &Value) -> Option<Value> {
    let name = item.get("name")?.as_str()?;
    let kind = item.get("kind")?.as_str()?;
    let path = item.get("path")?.as_str()?;
    let line = item.get("line")?.as_u64().filter(|&l| l >= 1)?;
    let bad_path = path.is_empty()
        || path.len() > TEXT_MAX
        || path.starts_with('/')
        || path.ends_with('/')
        || path.contains(['\\', '\0'])
        || path.as_bytes().get(1) == Some(&b':')
        || path.split('/').any(|s| matches!(s, "" | "." | ".."));
    if bad_path || name.is_empty() || name.len() > TEXT_MAX || !KINDS.contains(&kind) {
        return None;
    }
    let mut out = Map::new();
    out.insert("name".into(), json!(name));
    out.insert("kind".into(), json!(kind));
    out.insert("path".into(), json!(path));
    out.insert("line".into(), json!(line));
    match item.get("col") {
        None | Some(Value::Null) => {}
        Some(c) => {
            out.insert("col".into(), json!(c.as_u64()?));
        }
    }
    match item.get("container") {
        None | Some(Value::Null) => {}
        Some(Value::String(c)) if c.len() <= TEXT_MAX => {
            if !c.is_empty() {
                out.insert("container".into(), json!(c));
            }
        }
        Some(_) => return None,
    }
    Some(Value::Object(out))
}

/// Merges the contributors' results (`slot.call`'s `results`, each `{ plugin, priority, result }`)
/// in priority order (the higher first, the first listed on a tie), one item per path, line and
/// name, at most `limit`. A result with no `items` list is a contributor's failure, said in the
/// second part.
pub fn merge(results: &[Value], limit: usize) -> (Vec<Value>, Vec<Value>) {
    let mut order: Vec<&Value> = results.iter().collect();
    order.sort_by_key(|r| std::cmp::Reverse(r["priority"].as_i64().unwrap_or(0)));
    let mut items = Vec::new();
    let mut seen = HashSet::new();
    let mut errors = Vec::new();
    for r in order {
        let plugin = r["plugin"].as_str().unwrap_or("?");
        let Some(list) = r["result"].get("items").and_then(Value::as_array) else {
            errors.push(json!({ "plugin": plugin, "message": "answered no list of items" }));
            continue;
        };
        for item in list {
            if items.len() >= limit {
                break;
            }
            let Some(item) = validate(item) else { continue };
            let key = (
                item["path"].as_str().unwrap_or_default().to_owned(),
                item["line"].as_u64().unwrap_or_default(),
                item["name"].as_str().unwrap_or_default().to_owned(),
            );
            if seen.insert(key) {
                items.push(item);
            }
        }
    }
    (items, errors)
}

/// The handler `symbols.search { query, limit? }`: the merged symbols, and `errors`
/// (`{ plugin, message }`) when a contributor failed or the core refused the call. Fails only on
/// bad params.
pub fn search(slots: &mut dyn Slots, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["query", "limit"], "this tool")?;
    let query = args.string("query")?;
    if query.len() > QUERY_MAX {
        return Err(format!("query is over {QUERY_MAX} bytes"));
    }
    let limit = match params.get("limit") {
        None | Some(Value::Null) => DEFAULT_LIMIT,
        Some(l) => match l.as_u64() {
            Some(n) if n >= 1 => usize::try_from(n).unwrap_or(MAX_LIMIT).min(MAX_LIMIT),
            _ => return Err("limit must be a whole number from 1".into()),
        },
    };
    let answer = match slots.call(&json!({ "slot": SLOT, "args": { "query": query, "limit": limit } })) {
        Ok(answer) => answer,
        Err(why) => return Ok(json!({ "items": [], "errors": [{ "plugin": "core", "message": format!("{SLOT}: {why}") }] })),
    };
    let results = answer["results"].as_array().map_or(&[][..], Vec::as_slice);
    let (items, mut errors) = merge(results, limit);
    for e in answer["errors"].as_array().into_iter().flatten() {
        errors.push(json!({ "plugin": e["plugin"].as_str().unwrap_or("?"), "message": e["message"].as_str().unwrap_or("failed") }));
    }
    for e in &errors {
        eprintln!(
            "files: {} failed on {SLOT}: {}",
            e["plugin"].as_str().unwrap_or("?"),
            e["message"].as_str().unwrap_or("")
        );
    }
    let mut out = Map::new();
    out.insert("items".into(), Value::Array(items));
    if !errors.is_empty() {
        out.insert("errors".into(), Value::Array(errors));
    }
    Ok(Value::Object(out))
}
