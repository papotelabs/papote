//! Where the phone listener finds the built shell to serve ([`crate::phone`]). The Tauri app
//! embeds the shell in its own binary, where no HTTP server can read it: the phone listener
//! serves a folder, so the installed app must ship one (the Tauri resource `shell`, beside the
//! executable). The first folder with an `index.html` among, in this order:
//!
//! 1. `--shell-dir`, when the server was given one;
//! 2. the `PAPOTE_SHELL_DIR` environment variable;
//! 3. `shell` beside the executable (Windows, where Tauri puts `bundle.resources`),
//!    `resources/shell`, `../Resources/shell` (a macOS bundle) and `../lib/Papote/shell` (a Linux
//!    package: the executable in `/usr/bin`, the resources in `/usr/lib/<productName>`);
//! 4. in a debug build, `shell/dist` of the checkout that built the server (the dev loop).

use std::path::{Path, PathBuf};

/// Where to look, in order.
pub(crate) fn candidates(
    explicit: Option<&Path>,
    from_env: Option<PathBuf>,
    exe_dir: Option<&Path>,
    checkout: Option<&Path>,
) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    found.extend(explicit.map(Path::to_owned));
    found.extend(from_env.filter(|p| !p.as_os_str().is_empty()));
    if let Some(dir) = exe_dir {
        found.push(dir.join("shell"));
        found.push(dir.join("resources").join("shell"));
        found.push(dir.join("..").join("Resources").join("shell"));
        found.push(dir.join("..").join("lib").join("Papote").join("shell"));
    }
    if cfg!(debug_assertions)
        && let Some(root) = checkout
    {
        found.push(root.join("shell").join("dist"));
    }
    found
}

/// The first of `candidates` that is a folder holding `index.html`.
pub(crate) fn first_shell(candidates: &[PathBuf]) -> Option<PathBuf> {
    candidates
        .iter()
        .find(|dir| dir.join("index.html").is_file())
        .cloned()
}

/// The built shell for this process, as described in the module.
pub(crate) fn find(explicit: Option<&Path>) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    let exe_dir = exe.as_deref().and_then(Path::parent);
    let checkout = option_env!("PAPOTE_CHECKOUT").map(Path::new);
    let from_env = std::env::var_os("PAPOTE_SHELL_DIR").map(PathBuf::from);
    first_shell(&candidates(explicit, from_env, exe_dir, checkout))
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn the_candidates_come_in_the_documented_order() {
        let list = candidates(
            Some(Path::new("/a")),
            Some(PathBuf::from("/b")),
            Some(Path::new("/app")),
            Some(Path::new("/repo")),
        );
        assert_eq!(list[0], Path::new("/a"));
        assert_eq!(list[1], Path::new("/b"));
        assert_eq!(list[2], Path::new("/app").join("shell"));
        assert_eq!(list.len(), if cfg!(debug_assertions) { 7 } else { 6 });
        assert!(candidates(None, Some(PathBuf::new()), None, None).is_empty());
    }

    #[test]
    fn only_a_folder_with_an_index_is_a_shell() {
        let empty = tempfile::tempdir().unwrap();
        let built = tempfile::tempdir().unwrap();
        std::fs::write(built.path().join("index.html"), "<html>").unwrap();
        let list = vec![
            empty.path().to_owned(),
            built.path().join("missing"),
            built.path().to_owned(),
        ];
        assert_eq!(first_shell(&list).as_deref(), Some(built.path()));
        assert_eq!(first_shell(&list[..2]), None);
    }
}
