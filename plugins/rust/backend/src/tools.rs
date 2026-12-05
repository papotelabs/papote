//! The agent's tools (wiki: Rust plugin › The agent's tools): `status`, `definition`,
//! `references`, `hover`, `symbols` and `diagnostics`. Schemas are objects with
//! `additionalProperties: false`; a refusal is the tool's result with `isError`. A server still
//! indexing is not an error: the answer says `busy: true`, and the agent calls again. The tools
//! themselves are `papote-plugin-common`'s; the descriptions, which are Rust's, are here.

pub use papote_plugin_common::tools::{MAX_PLACES, NAMES, call, status};
use papote_plugin_common::tools::{object, place_schema};
use serde_json::{Value, json};

/// The tools' names, descriptions and argument schemas: rust-analyzer's, then cargo's.
pub fn tools() -> Value {
    let mut all = analyzer_tools();
    if let (Value::Array(all), Value::Array(cargo)) = (&mut all, crate::cargo::tools()) {
        all.extend(cargo);
    }
    all
}

fn analyzer_tools() -> Value {
    json!([
        {
            "name": "status",
            "description": "Whether rust-analyzer runs (starting it if not), its version, the project's root, what it is working on \
                            (indexing, checking) and the files it was asked about. Call it when another tool says it is busy.",
            "inputSchema": object(json!({}), &[]),
        },
        {
            "name": "definition",
            "description": "Where the symbol at a place is defined: its file, line, column and that line's text. kind: definition \
                            (default), type (the definition of its type) or implementation (the impls of a trait or trait method). \
                            Places outside the workspace (std, registry crates) have an absolute path and external: true.",
            "inputSchema": place_schema(json!({
                "kind": { "type": "string", "enum": ["definition", "type", "implementation"], "description": "What to find; default definition." },
            })),
        },
        {
            "name": "references",
            "description": "Every use of the symbol at a place, across the workspace, grouped by file, each with its line's text. \
                            Follows imports, re-exports and macros, unlike a text search.",
            "inputSchema": place_schema(json!({
                "includeDeclaration": { "type": "boolean", "description": "Also list the declaration itself; default false." },
            })),
        },
        {
            "name": "hover",
            "description": "The type, signature and documentation of the symbol at a place, as Markdown.",
            "inputSchema": place_schema(json!({})),
        },
        {
            "name": "symbols",
            "description": "With path: the file's outline (modules, types, functions, impls, fields), nested by depth. With query: a \
                            fuzzy search for a name across the workspace and its dependencies. Give one of them.",
            "inputSchema": object(json!({
                "path": { "type": "string", "description": "A file, relative to the workspace folder: its outline." },
                "query": { "type": "string", "description": "A name, or part of one: where it is defined." },
            }), &[]),
        },
        {
            "name": "diagnostics",
            "description": "rust-analyzer's errors and warnings, with cargo check's after a change, for one file (path) or every file \
                            it has looked at. Says busy while it is still indexing or checking: the list may then be incomplete.",
            "inputSchema": object(json!({
                "path": { "type": "string", "description": "A file, relative to the workspace folder; none: every file." },
            }), &[]),
        },
    ])
}
