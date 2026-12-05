//! The agent's tools, as the Rust plugin's: `status`, `definition`, `references`, `hover`,
//! `symbols` and `diagnostics`. Schemas are objects with `additionalProperties: false`; a
//! refusal is the tool's result with `isError`. A server still loading is not an error: the
//! answer says `busy: true`, and the agent calls again. The tools themselves are
//! `papote-plugin-common`'s; the descriptions, which are TypeScript's, are here.

pub use papote_plugin_common::tools::{MAX_PLACES, NAMES, call, status};
use papote_plugin_common::tools::{object, place_schema};
use serde_json::{Value, json};

/// The tools' names, descriptions and argument schemas.
pub fn tools() -> Value {
    json!([
        {
            "name": "status",
            "description": "Whether typescript-language-server runs (starting it if not), its version, the workspace's root, what it \
                            is working on (loading a project) and the files it was asked about. Call it when another tool says it is busy.",
            "inputSchema": object(json!({}), &[]),
        },
        {
            "name": "definition",
            "description": "Where the symbol at a place is defined: its file, line, column and that line's text. kind: definition \
                            (default), type (the definition of its type) or implementation (the classes implementing an interface, \
                            or a method's implementations). Places outside the workspace (TypeScript's lib.*.d.ts, a global \
                            install) have an absolute path and external: true; node_modules is inside.",
            "inputSchema": place_schema(json!({
                "kind": { "type": "string", "enum": ["definition", "type", "implementation"], "description": "What to find; default definition." },
            })),
        },
        {
            "name": "references",
            "description": "Every use of the symbol at a place, across its project, grouped by file, each with its line's text. \
                            Follows imports, re-exports and aliases, unlike a text search.",
            "inputSchema": place_schema(json!({
                "includeDeclaration": { "type": "boolean", "description": "Also list the declaration itself; default false." },
            })),
        },
        {
            "name": "hover",
            "description": "The type, signature and JSDoc of the symbol at a place, as Markdown.",
            "inputSchema": place_schema(json!({})),
        },
        {
            "name": "symbols",
            "description": "With path: the file's outline (classes, interfaces, functions, methods, properties, variables), nested by \
                            depth. With query: a search for a name across the project. Give one of them.",
            "inputSchema": object(json!({
                "path": { "type": "string", "description": "A file, relative to the workspace folder: its outline." },
                "query": { "type": "string", "description": "A name, or part of one: where it is defined." },
            }), &[]),
        },
        {
            "name": "diagnostics",
            "description": "The type checker's errors and warnings for one file (path), or for every file the server has opened. \
                            It does not check files nobody opened: run `tsc --noEmit` for the whole project.",
            "inputSchema": object(json!({
                "path": { "type": "string", "description": "A file, relative to the workspace folder; none: every file opened." },
            }), &[]),
        },
    ])
}

/// A diagnostic's code as text: TypeScript's numbers as `tsc` prints them (`TS2322`).
pub fn code_of(item: &Value) -> Option<String> {
    match item.get("code") {
        Some(Value::String(code)) => Some(code.clone()),
        Some(Value::Number(code)) => {
            let typescript = item.get("source").and_then(Value::as_str).is_none_or(|source| source == "typescript" || source == "ts");
            Some(if typescript { format!("TS{code}") } else { code.to_string() })
        }
        _ => None,
    }
}
