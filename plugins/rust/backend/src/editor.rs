//! What the plugin gives Files' editor through its slots (wiki: Code editor widget, Extension
//! points): `files.editor.definition`, `.typeDefinition`, `.implementation`, `.references`,
//! `files.editor.hover` and `files.editor.diagnostics`. The handlers are
//! `papote-plugin-common`'s; Rust's part is which files they are about.

use papote_plugin_common::editor::source_path;
pub use papote_plugin_common::editor::{EDITOR_TIMEOUT, HANDLERS, call, none};
use serde_json::Value;

use crate::server::RustAnalyzer;

/// The file an editor call is about, when it is a Rust file.
pub fn rust_path(params: &Value) -> Result<Option<String>, String> {
    source_path::<RustAnalyzer>(params)
}
