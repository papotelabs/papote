//! The outline of a file and the symbols of the workspace.

use serde_json::{Value, json};

use super::position::{line_cols, range_end, synced};
use super::{
    DEFAULT_SYMBOLS, EDITOR_TIMEOUT, MAX_DEPTH, MAX_SYMBOLS, MAX_WORKSPACE_SYMBOLS,
    WORKSPACE_TIMEOUT,
};
use crate::host::Host;
use crate::paths;
use crate::server::Server;
use crate::session::{Failure, Session};

/// The editor's name for an LSP `SymbolKind` (the contract's `SymbolKind`).
pub(super) fn symbol_kind(kind: &Value) -> Option<&'static str> {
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
pub(super) fn document_symbol(symbol: &Value, depth: usize, budget: &mut usize) -> Option<Value> {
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
/// A flat `SymbolInformation[]` nested by range containment: a symbol inside another's range is
/// its child; the others stay at the top, in the order of their position.
pub(super) fn nest_symbols(list: &[Value]) -> Vec<Value> {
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
pub(super) fn symbols<S: Server>(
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
