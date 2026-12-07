//! `plugin.reveal`: a plugin's view asks Papote to show a folder of this computer in the file
//! manager ("Show in Explorer"), for a folder outside the workspace that no file view can open
//! (Monitor's storage rows, the Docker volumes).
//!
//! **The permission model.** All of these must hold, each checked here and never on the view's
//! word:
//! - the plugin is added to the workspace with `permissions.host: ["reveal"]` in its **recorded**
//!   grant ([`HostCapability::Reveal`], not large: it opens a window the person sees, nothing
//!   more), read at each call;
//! - the path is absolute, without `..`, NUL or a network (`\\host`) form
//!   ([`check_requested`]) and exists;
//! - what is opened is a **folder**: for a file, its folder, never the file, so nothing is run
//!   or opened by a program that handles its type (no `.exe`, no `.lnk` target);
//! - the file manager is started by `papote-process` with the folder as its only argument, a
//!   short time limit and no shell, so the path is never read as a command line;
//! - the server runs on the person's computer: where it has no file manager (a hosted
//!   container) the start fails and the view is told so.
//!
//! The view learns only `{ opened }` or an error: nothing of the folder is read back.

use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::granted_roots::check_requested;
use papote_core::plugin::host::HostCapability;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::Duration;
use ts_rs::TS;

/// How long the file manager's starting may take before it is stopped.
const START_LIMIT: Duration = Duration::from_secs(10);

/// `plugin.reveal` params. Refused `-32602` for a path that is not absolute or has `..` or a
/// network form, `-32002` when the plugin does not hold `reveal`, `-32001` for a path that is
/// not there, `-32603` when the file manager did not start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginRevealParams {
    /// The workspace the plugin is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
    /// An absolute path of a folder, or of a file whose folder is shown.
    pub path: String,
}

/// `plugin.reveal` result.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PluginRevealResult {
    /// The folder the file manager was asked to show.
    pub opened: String,
}

impl App {
    /// `plugin.reveal`.
    pub(crate) async fn plugin_reveal(&self, params: Value) -> Result<Value, RpcError> {
        let p: PluginRevealParams = parse_params(params)?;
        let held = self
            .plugins
            .holds_host(&p.workspace, &p.plugin, HostCapability::Reveal)
            .await?;
        if !held {
            return Err(RpcError::new(
                codes::CONFLICT,
                "the plugin does not hold the `reveal` permission",
            ));
        }
        let asked = check_requested(&p.path)
            .map_err(|e| RpcError::new(codes::INVALID_PARAMS, e.to_string()))?;
        let folder = folder_of(&asked).await?;
        open_folder(&folder).await?;
        to_json(&PluginRevealResult {
            opened: folder.to_string_lossy().into_owned(),
        })
    }
}

/// The folder to show: `path` itself when it is a folder, else the folder holding it.
async fn folder_of(path: &Path) -> Result<PathBuf, RpcError> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || {
        let meta = std::fs::metadata(&path)
            .map_err(|_| RpcError::new(codes::NOT_FOUND, "no such file or folder"))?;
        if meta.is_dir() {
            return Ok(path);
        }
        path.parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| RpcError::new(codes::NOT_FOUND, "no folder to show"))
    })
    .await
    .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?
}

/// The file manager and its arguments for `folder`, on this system.
fn manager(folder: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    let arg = folder.as_os_str().to_owned();
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot")
            .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
        (root.join("explorer.exe"), vec![arg])
    } else if cfg!(target_os = "macos") {
        (PathBuf::from("/usr/bin/open"), vec![arg])
    } else {
        (PathBuf::from("xdg-open"), vec![arg])
    }
}

async fn open_folder(folder: &Path) -> Result<(), RpcError> {
    let (program, args) = manager(folder);
    let spec = papote_process::Spec::new(&program).args(args);
    let limits = papote_process::Limits {
        timeout: START_LIMIT,
        max_output: 4096,
    };
    let finished = papote_process::run(&spec, limits).await.map_err(|e| {
        RpcError::new(
            codes::INTERNAL,
            format!("the file manager could not be started: {e}"),
        )
    })?;
    match finished.status {
        None => Err(RpcError::new(
            codes::INTERNAL,
            "the file manager took too long to start",
        )),
        // Windows' explorer ends with 1 when it showed the folder: only a start counts there.
        Some(status) if status.success() || cfg!(windows) => Ok(()),
        Some(status) => Err(RpcError::new(
            codes::INTERNAL,
            format!("the file manager ended with {status}"),
        )),
    }
}

#[cfg(test)]
mod tests {
    // Test helpers panic on a broken setup: that is a failing test.
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[tokio::test]
    async fn a_file_is_shown_by_its_folder_and_a_missing_path_is_refused() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("a.txt");
        std::fs::write(&file, "x").unwrap();
        assert_eq!(folder_of(&file).await.unwrap(), dir.path());
        assert_eq!(folder_of(dir.path()).await.unwrap(), dir.path());
        let err = folder_of(&dir.path().join("none")).await.unwrap_err();
        assert_eq!(err.code, codes::NOT_FOUND);
    }

    #[test]
    fn the_manager_gets_the_folder_as_its_only_argument() {
        let (_, args) = manager(Path::new("/some/dir"));
        assert_eq!(args, [std::ffi::OsString::from("/some/dir")]);
    }
}
