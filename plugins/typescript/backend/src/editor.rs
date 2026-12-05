//! What the plugin gives Files' editor through its slots (wiki: Code editor widget, Extension
//! points): `files.editor.definition`, `.typeDefinition`, `.implementation`, `.references`,
//! `files.editor.hover` and `files.editor.diagnostics`. The handlers are
//! `papote-plugin-common`'s; TypeScript's part is which files they are about.

use papote_plugin_common::editor::source_path as common_source_path;
pub use papote_plugin_common::editor::{EDITOR_TIMEOUT, HANDLERS, call, none};
use serde_json::Value;

use crate::server::TypeScriptServer;

/// The file an editor call is about, when it is a TypeScript or JavaScript file.
pub fn source_path(params: &Value) -> Result<Option<String>, String> {
    common_source_path::<TypeScriptServer>(params)
}
