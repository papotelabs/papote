//! Paths. The component sees the workspace as `/workspace`, rust-analyzer and cargo see it at
//! its real path on the host (`root`, `/`-separated), and the agent and the editor name files
//! relative to the workspace folder. The paths, URIs and places are `papote-plugin-common`'s;
//! what is Rust's is here.

use papote_plugin_common::paths::relative;

/// The host folder of the `Cargo.toml` `cargo locate-project --message-format plain` printed,
/// `/`-separated.
pub fn root_of_manifest(output: &str) -> Result<String, String> {
    let line = output.lines().map(str::trim).find(|line| !line.is_empty()).ok_or("cargo locate-project printed nothing")?;
    let path = line.replace('\\', "/");
    let root = path.strip_suffix("/Cargo.toml").ok_or_else(|| format!("cargo locate-project printed {line}, not a Cargo.toml"))?;
    Ok(root.to_owned())
}

/// Whether a host path is absolute: `/…`, or a drive (`C:/…`).
fn is_absolute(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with('/') || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}

/// Where a file cargo names is, as the LSP tools say it: relative to the workspace (`root`), or
/// its host path and `true` when outside. cargo names files relative to its own workspace's root
/// (`cargo_root`, a parent's when the project is a member of one), or by their absolute path.
pub fn cargo_place(root: &str, cargo_root: &str, file: &str) -> (String, bool) {
    let file = file.replace('\\', "/");
    let absolute = if is_absolute(&file) { file } else { format!("{}/{}", cargo_root.trim_end_matches('/'), file.trim_start_matches("./")) };
    match relative(root, &absolute) {
        Some(inside) => (inside, false),
        None => (absolute, true),
    }
}

/// Whether a host folder is a Windows one (a drive, or a share).
pub fn is_windows_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    path.starts_with("//") || (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
}
