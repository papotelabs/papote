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
//! - what is shown is a **folder**: for a file or a link, the folder holding it, never the file,
//!   so nothing is run or opened by a program that handles its type (no `.exe`, no `.lnk`
//!   target); a link on the way that leads to a network share is refused before it is followed;
//! - the folder is **opened first** ([`pin`]) and shown by the real path read once it is open,
//!   so a plugin that writes there cannot swap it for a file between the check and the start: on
//!   Windows the handle is held without delete sharing while the file manager starts, so the
//!   folder cannot be renamed or removed; on Unix the real path must name the folder opened;
//! - the file manager **selects** the folder rather than opens it where it can (Windows
//!   `explorer.exe /select,`, macOS `open -R`, which reveals in Finder and never launches);
//!   an app bundle (`X.app`) is refused on macOS all the same; `xdg-open` gets a trailing
//!   `/`, so a file at that name cannot be opened;
//! - the file manager is started by `papote-process` with the folder as its only path, a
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
        let pinned = pin_blocking(asked).await?;
        let os = Os::this();
        refuse_bundle(os, &pinned.real)?;
        start_manager(os, &pinned.real).await?;
        // Held until the file manager has started: the folder could not move in between.
        drop(pinned.handle);
        to_json(&PluginRevealResult {
            opened: pinned.real.to_string_lossy().into_owned(),
        })
    }
}

/// The folder to show, held open ([`pin`]).
#[derive(Debug)]
struct Pinned {
    /// The folder, open. On Windows without delete sharing: while it is held, neither the
    /// folder nor one above it can be renamed or removed, so no file can take its place.
    handle: std::fs::File,
    /// The folder's real path, read once it was open: no link left in it, never a verbatim
    /// (`\\?\`) form, which the file managers do not all read.
    real: PathBuf,
}

async fn pin_blocking(asked: PathBuf) -> Result<Pinned, RpcError> {
    tokio::task::spawn_blocking(move || pin(&asked))
        .await
        .map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?
}

/// Opens the folder to show for `asked`: `asked` itself when it is a folder, else (a file, a
/// link) the folder holding it; a link is never followed at its end. A link on the way that
/// leads to a network share is refused before anything follows it. Blocking.
fn pin(asked: &Path) -> Result<Pinned, RpcError> {
    no_network_link(asked)?;
    let gone = |_| RpcError::new(codes::NOT_FOUND, "no such file or folder");
    let meta = std::fs::symlink_metadata(asked).map_err(gone)?;
    let folder = if meta.is_dir() {
        asked
    } else {
        asked
            .parent()
            .ok_or_else(|| RpcError::new(codes::NOT_FOUND, "no folder to show"))?
    };
    let handle = open_folder(folder).map_err(gone)?;
    let held = handle.metadata().map_err(gone)?;
    if !held.is_dir() {
        return Err(RpcError::new(codes::NOT_FOUND, "no folder to show"));
    }
    let real = real_path(&handle, folder)?;
    same_folder(&held, &real)?;
    Ok(Pinned { handle, real })
}

/// Refuses `path` when a link among its folders (read from the top down, each before what is
/// under it) leads to a network share: following it would send the person's NTLM
/// credentials to that host.
fn no_network_link(path: &Path) -> Result<(), RpcError> {
    let mut above: Vec<&Path> = path.ancestors().collect();
    above.reverse();
    for at in above {
        let Ok(meta) = std::fs::symlink_metadata(at) else {
            // Missing: nothing under it can be followed either.
            return Ok(());
        };
        if meta.file_type().is_symlink() && crate::fs_read::reaches_network(at) {
            return Err(RpcError::new(
                codes::INVALID_PARAMS,
                "the path goes through a link to a network share",
            ));
        }
    }
    Ok(())
}

/// The folder `dir`, open for reading its attributes. On Windows without delete sharing (see
/// [`Pinned::handle`]); a folder is opened only with backup semantics.
fn open_folder(dir: &Path) -> std::io::Result<std::fs::File> {
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_SHARE_READ: u32 = 0x1;
        const FILE_SHARE_WRITE: u32 = 0x2;
        const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
        options
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
    }
    options.open(dir)
}

/// The real path of the folder open in `handle`: on Linux read from the handle itself
/// (`/proc/self/fd`), elsewhere the path resolved while the handle holds it. A network form
/// is refused; a verbatim disk path loses its `\\?\`.
fn real_path(handle: &std::fs::File, dir: &Path) -> Result<PathBuf, RpcError> {
    let gone = |_| RpcError::new(codes::NOT_FOUND, "no such file or folder");
    #[cfg(target_os = "linux")]
    let real = {
        use std::os::fd::AsRawFd;
        std::fs::read_link(format!("/proc/self/fd/{}", handle.as_raw_fd()))
            .or_else(|_| std::fs::canonicalize(dir))
            .map_err(gone)?
    };
    #[cfg(not(target_os = "linux"))]
    let real = {
        let _ = handle;
        std::fs::canonicalize(dir).map_err(gone)?
    };
    plain(&real).ok_or_else(|| {
        RpcError::new(
            codes::INVALID_PARAMS,
            "the folder is on a network share or a device",
        )
    })
}

/// `path` without its verbatim prefix (`\\?\C:\x` is `C:\x`); `None` for a network
/// share or a device, verbatim or not.
fn plain(path: &Path) -> Option<PathBuf> {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Some(path.to_path_buf());
    };
    match prefix.kind() {
        Prefix::Disk(_) => Some(path.to_path_buf()),
        Prefix::VerbatimDisk(letter) => {
            let mut plain = PathBuf::from(format!("{}:\\", char::from(letter)));
            plain.extend(
                path.components()
                    .skip(1)
                    .filter(|c| *c != Component::RootDir),
            );
            Some(plain)
        }
        _ => None,
    }
}

/// On Unix, that `real` names the very folder `held` describes (same device and inode):
/// one swapped in after the open is refused. On Windows the handle's sharing already keeps
/// the folder in place.
fn same_folder(held: &std::fs::Metadata, real: &Path) -> Result<(), RpcError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let moved = || RpcError::new(codes::NOT_FOUND, "the folder moved while it was opened");
        let now = std::fs::symlink_metadata(real).map_err(|_| moved())?;
        if !now.is_dir() || (now.dev(), now.ino()) != (held.dev(), held.ino()) {
            return Err(moved());
        }
    }
    #[cfg(not(unix))]
    let _ = (held, real);
    Ok(())
}

/// The systems whose file manager is started differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Os {
    Windows,
    Mac,
    /// Linux and the other Unix systems: `xdg-open`.
    Other,
}

impl Os {
    fn this() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else if cfg!(target_os = "macos") {
            Self::Mac
        } else {
            Self::Other
        }
    }
}

/// On macOS an app bundle (`X.app`) is a folder that `open` would launch: refused, though
/// `open -R` only reveals it, so a change of the opener cannot make it launch.
fn refuse_bundle(os: Os, real: &Path) -> Result<(), RpcError> {
    let bundle = real
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("app"));
    if os == Os::Mac && bundle {
        return Err(RpcError::new(
            codes::INVALID_PARAMS,
            "an app bundle is not revealed",
        ));
    }
    Ok(())
}

/// The file manager and its arguments for showing `folder` on `os`: it is selected in its
/// parent where the file manager can (never opened, so a file put in its place is not run),
/// else given with a trailing separator, which no file matches.
fn manager(os: Os, folder: &Path) -> (PathBuf, Vec<std::ffi::OsString>) {
    let arg = folder.as_os_str().to_owned();
    match os {
        Os::Windows => {
            let root = std::env::var_os("SystemRoot")
                .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from);
            // `/select,` then the path as its own argument: quoted alone when it has a space,
            // which explorer reads; `"/select,C:\a b"` it does not.
            (root.join("explorer.exe"), vec!["/select,".into(), arg])
        }
        Os::Mac => (PathBuf::from("/usr/bin/open"), vec!["-R".into(), arg]),
        Os::Other => {
            let mut arg = arg;
            if !arg.to_string_lossy().ends_with('/') {
                arg.push("/");
            }
            (PathBuf::from("xdg-open"), vec![arg])
        }
    }
}

/// The spec starting [`manager`]'s program. On Windows the path (argument 1, after
/// `/select,`) is always quoted: explorer reads a comma in an unquoted path as a separator.
fn manager_spec(os: Os, folder: &Path) -> papote_process::Spec {
    let (program, args) = manager(os, folder);
    let spec = papote_process::Spec::new(&program).args(args);
    if os == Os::Windows {
        spec.quote_arg_always(1)
    } else {
        spec
    }
}

async fn start_manager(os: Os, folder: &Path) -> Result<(), RpcError> {
    let spec = manager_spec(os, folder);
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
#[path = "plugin_reveal_tests.rs"]
mod tests;
