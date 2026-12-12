//! The `symbols` tool: a file's outline (`documentSymbol`), or a search of the workspace
//! (`workspace/symbol`), at most [`MAX_PLACES`] items either way.

use std::time::Duration;

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use super::{Lines, MAX_PLACES, location};
use crate::host::Host;
use crate::server::Server;
use crate::session::{Failure, Session};

/// LSP's symbol kinds, by number.
pub fn kind_name(kind: u64) -> &'static str {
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
        "enum member",
        "struct",
        "event",
        "operator",
        "type parameter",
    ];
    usize::try_from(kind)
        .ok()
        .and_then(|kind| NAMES.get(kind.checked_sub(1)?))
        .copied()
        .unwrap_or("symbol")
}

/// The kind of a symbol of the server's answer, by name.
fn kind_of(symbol: &Value) -> &'static str {
    kind_name(symbol.get("kind").and_then(Value::as_u64).unwrap_or(0))
}

/// A string field of a symbol, empty when missing.
fn name_of(symbol: &Value) -> &str {
    symbol
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
}

/// A string field of a symbol, when there and not empty.
fn non_empty<'a>(symbol: &'a Value, key: &str) -> Option<&'a str> {
    symbol
        .get(key)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

/// The outline of a hierarchical `documentSymbol` answer, flat, with each item's depth.
fn outline(symbols: &[Value], depth: usize, out: &mut Vec<Value>) {
    for symbol in symbols {
        if out.len() >= MAX_PLACES {
            return;
        }
        let line = symbol
            .pointer("/selectionRange/start/line")
            .or_else(|| symbol.pointer("/location/range/start/line"))
            .and_then(Value::as_u64)
            .unwrap_or(0)
            .saturating_add(1);
        let mut item = json!({
            "name": name_of(symbol),
            "kind": kind_of(symbol),
            "line": line,
            "depth": depth,
        });
        if let Some(detail) = non_empty(symbol, "detail") {
            item["detail"] = json!(detail);
        }
        out.push(item);
        if let Some(children) = symbol.get("children").and_then(Value::as_array) {
            outline(children, depth + 1, out);
        }
    }
}

pub(super) fn symbols<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    args: &Args<'_>,
    timeout: Duration,
) -> Result<Value, Failure> {
    match (
        args.opt_string("path").map_err(Failure::Error)?,
        args.opt_string("query").map_err(Failure::Error)?,
    ) {
        (Some(path), None) => file_outline(session, host, path, timeout),
        (None, Some(query)) => search(session, host, query, timeout),
        _ => Err(Failure::Error(
            "give path (a file's outline) or query (a search), one of them".to_owned(),
        )),
    }
}

fn file_outline<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    path: &str,
    timeout: Duration,
) -> Result<Value, Failure> {
    let path = S::tool_path(path).map_err(Failure::Error)?;
    let uri = session.sync(host, &path)?;
    let answer = session.request(
        "textDocument/documentSymbol",
        json!({ "textDocument": { "uri": uri } }),
        timeout,
    )?;
    let mut items = Vec::new();
    outline(
        answer.as_array().map(Vec::as_slice).unwrap_or_default(),
        0,
        &mut items,
    );
    Ok(json!({ "path": path, "symbols": items }))
}

fn search<S: Server>(
    session: &mut Session<S>,
    host: &dyn Host,
    query: &str,
    timeout: Duration,
) -> Result<Value, Failure> {
    S::prepare_symbol_search(session, host)?;
    let answer = session.request("workspace/symbol", json!({ "query": query }), timeout)?;
    let mut lines = Lines::default();
    let found: Vec<Value> = answer
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default()
        .iter()
        .take(MAX_PLACES)
        .filter_map(|symbol| found_symbol(session, host, &mut lines, symbol))
        .collect();
    Ok(json!({ "query": query, "count": found.len(), "symbols": found }))
}

/// One symbol a search found, as a place with its name, kind and container.
fn found_symbol<S: Server>(
    session: &Session<S>,
    host: &dyn Host,
    lines: &mut Lines,
    symbol: &Value,
) -> Option<Value> {
    let mut item = location(session, host, lines, symbol.get("location")?)?;
    item["name"] = json!(name_of(symbol));
    item["kind"] = json!(kind_of(symbol));
    if let Some(container) = non_empty(symbol, "containerName") {
        item["container"] = json!(container);
    }
    Some(item)
}
