//! Paths and places. The component sees the workspace as `/workspace`, the server sees it at its
//! real path on the host (`root`, `/`-separated), and the agent and the editor name files
//! relative to the workspace folder. The paths, URIs and places are `papote-plugin-common`'s;
//! what is TypeScript's is here.

pub use papote_plugin_common::paths::{WORKSPACE, checked, path_of_uri, place, relative, uri_of, utf16_col};
use papote_plugin_common::server::Server;

use crate::server::TypeScriptServer;

/// The host folder `node -p process.cwd()` printed, run in the workspace, `/`-separated.
pub fn root_of_cwd(output: &str) -> Result<String, String> {
    let line = output.lines().map(str::trim).find(|line| !line.is_empty()).ok_or("node printed no folder")?;
    let root = line.replace('\\', "/");
    let root = root.trim_end_matches('/');
    if root.is_empty() {
        return Ok("/".to_owned());
    }
    Ok(root.to_owned())
}

/// The LSP language id of a TypeScript or JavaScript file, by its extension; `None` for any
/// other file.
pub fn language_id(path: &str) -> Option<&'static str> {
    let name = path.rsplit('/').next().unwrap_or(path);
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() {
        return None;
    }
    match ext.to_ascii_lowercase().as_str() {
        "ts" | "mts" | "cts" => Some("typescript"),
        "tsx" => Some("typescriptreact"),
        "js" | "mjs" | "cjs" => Some("javascript"),
        "jsx" => Some("javascriptreact"),
        _ => None,
    }
}

/// Whether `path` is a TypeScript or JavaScript file.
pub fn is_source(path: &str) -> bool {
    language_id(path).is_some()
}

/// The UTF-16 column where `symbol` is on `line`: its first occurrence as a whole word (a
/// JavaScript identifier holds letters, digits, `_` and `$`), else its first occurrence at all.
pub fn find_symbol(line: &str, symbol: &str) -> Option<u32> {
    papote_plugin_common::paths::find_symbol(line, symbol, TypeScriptServer::is_ident)
}
