//! Paths and places. The component sees the workspace as `/workspace`, rust-analyzer sees it at
//! its real path on the host (`root`, `/`-separated), and the agent and the editor name files
//! relative to the workspace folder. The paths, URIs and places are `papote-plugin-common`'s;
//! what is Rust's is here.

pub use papote_plugin_common::paths::{WORKSPACE, checked, path_of_uri, place, relative, uri_of, utf16_col};
use papote_plugin_common::server::Server;

use crate::server::RustAnalyzer;

/// The host folder of the `Cargo.toml` `cargo locate-project --message-format plain` printed,
/// `/`-separated.
pub fn root_of_manifest(output: &str) -> Result<String, String> {
    let line = output.lines().map(str::trim).find(|line| !line.is_empty()).ok_or("cargo locate-project printed nothing")?;
    let path = line.replace('\\', "/");
    let root = path.strip_suffix("/Cargo.toml").ok_or_else(|| format!("cargo locate-project printed {line}, not a Cargo.toml"))?;
    Ok(root.to_owned())
}

/// The UTF-16 column where `symbol` is on `line`: its first occurrence as a whole word, else
/// its first occurrence at all.
pub fn find_symbol(line: &str, symbol: &str) -> Option<u32> {
    papote_plugin_common::paths::find_symbol(line, symbol, RustAnalyzer::is_ident)
}
