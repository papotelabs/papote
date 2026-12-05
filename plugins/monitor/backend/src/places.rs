//! Where Papote's storage is: the data folder, the app's log folder and the workspaces' folders.
//!
//! - **The data folder** is papote-server's `--data-dir` (`crates/papote-server/src/config.rs`,
//!   where it is required), read from the server's command line. When that cannot be read, the
//!   desktop app's: the app data folder of `app.papote` (`crates/papote-app/src/main.rs`,
//!   Tauri's `app_data_dir`: `%APPDATA%\app.papote` on Windows, `~/Library/Application
//!   Support/app.papote` on macOS, `$XDG_DATA_HOME/app.papote` or `~/.local/share/app.papote`
//!   elsewhere). A debug build's is its `dev` subfolder, which the command line names.
//! - **The log folder** is Tauri's `app_log_dir` (`%LOCALAPPDATA%\app.papote\logs`,
//!   `~/Library/Logs/app.papote`, `~/.local/share/app.papote/logs`), its `dev` subfolder for a
//!   debug build. Known only when the data folder is the app's own: a server started with
//!   another `--data-dir` (the dev script's) has no `papote.log`.
//! - **A workspace's folder** is not given to a native backend (`PAPOTE_WORKSPACE` is its slug).
//!   It is worked out from a folder seen inside it: a tool call's working folder, or the
//!   working folder of an agent session, language server or terminal the server runs.

use std::path::{Component, Path, PathBuf};

/// The desktop app's identifier, the name of its data and log folders.
pub const APP_ID: &str = "app.papote";

/// The OS's base folders, as Tauri resolves the app's folders from them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Bases {
    /// Roaming app data on Windows (`dirs::data_dir`).
    pub data: Option<PathBuf>,
    /// Local app data on Windows (`dirs::data_local_dir`).
    pub local: Option<PathBuf>,
    pub home: Option<PathBuf>,
    /// macOS keeps logs under `~/Library/Logs`.
    pub macos: bool,
}

impl Bases {
    /// This computer's.
    pub fn here() -> Bases {
        Bases {
            data: dirs::data_dir(),
            local: dirs::data_local_dir(),
            home: dirs::home_dir(),
            macos: cfg!(target_os = "macos"),
        }
    }

    /// The installed app's data folder.
    pub fn app_data(&self) -> Option<PathBuf> {
        Some(self.data.as_ref()?.join(APP_ID))
    }

    /// The installed app's log folder.
    fn app_logs(&self) -> Option<PathBuf> {
        if self.macos {
            Some(self.home.as_ref()?.join("Library/Logs").join(APP_ID))
        } else {
            Some(self.local.as_ref()?.join(APP_ID).join("logs"))
        }
    }

    /// The log folder of the app whose data folder is `data_folder`: the installed app's, or a
    /// debug build's `dev` one; `None` for a data folder the app does not use.
    pub fn log_folder(&self, data_folder: &Path) -> Option<PathBuf> {
        let app = self.app_data()?;
        let logs = self.app_logs()?;
        if same_path(data_folder, &app) {
            Some(logs)
        } else if same_path(data_folder, &app.join("dev")) {
            Some(logs.join("dev"))
        } else {
            None
        }
    }
}

/// Where the data folder was learned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    /// papote-server's `--data-dir`.
    CommandLine,
    /// The installed app's, the command line being unreadable.
    Default,
}

impl Source {
    pub fn as_str(self) -> &'static str {
        match self {
            Source::CommandLine => "commandLine",
            Source::Default => "default",
        }
    }
}

/// The value of `--data-dir` in `cmd` (`--data-dir <dir>`, or `--data-dir=<dir>` should a
/// launcher write it so), the last one winning as in the server's parser.
pub fn data_dir_arg(cmd: &[String]) -> Option<PathBuf> {
    let mut found = None;
    let mut args = cmd.iter().skip(1);
    while let Some(arg) = args.next() {
        if arg == "--data-dir" {
            found = args.next().map(PathBuf::from);
        } else if let Some(v) = arg.strip_prefix("--data-dir=") {
            found = Some(PathBuf::from(v));
        }
    }
    found.filter(|p| !p.as_os_str().is_empty())
}

/// The data folder: `--data-dir` of the server's `cmd`, made absolute against the server's
/// working folder `cwd` when relative; else the installed app's.
pub fn data_folder(cmd: &[String], cwd: Option<&Path>, bases: &Bases) -> Option<(PathBuf, Source)> {
    if let Some(dir) = data_dir_arg(cmd) {
        let dir = match cwd {
            Some(cwd) if dir.is_relative() => cwd.join(dir),
            _ => dir,
        };
        return Some((dir, Source::CommandLine));
    }
    Some((bases.app_data()?, Source::Default))
}

/// The workspace folder holding `seen`, when it has something to measure: the folder before a
/// `.papote/work/<name>` (a worktree), else the nearest folder at or above `seen` holding a
/// `.papote` folder. `None` when that `.papote` has neither `work` nor `mockups`, or there is
/// none.
pub fn workspace_root(seen: &Path) -> Option<PathBuf> {
    let parts: Vec<Component<'_>> = seen.components().collect();
    let in_worktree = parts
        .windows(2)
        .position(|w| w[0].as_os_str() == ".papote" && w[1].as_os_str() == "work");
    let root = match in_worktree {
        Some(i) => parts[..i].iter().collect::<PathBuf>(),
        None => seen
            .ancestors()
            .find(|a| a.join(".papote").is_dir())?
            .to_path_buf(),
    };
    let papote = root.join(".papote");
    (papote.join("work").is_dir() || papote.join(crate::disk::MOCKUPS_FOLDER).is_dir())
        .then_some(root)
}

/// Whether `a` and `b` name the same folder: compared by components, without case on Windows
/// and macOS, whose usual file systems ignore it.
pub fn same_path(a: &Path, b: &Path) -> bool {
    let fold = |p: &Path| -> Vec<String> {
        p.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| {
                let s = c.as_os_str().to_string_lossy();
                if cfg!(any(windows, target_os = "macos")) {
                    s.to_lowercase()
                } else {
                    s.into_owned()
                }
            })
            .collect()
    };
    fold(a) == fold(b)
}

#[cfg(test)]
#[path = "places_tests.rs"]
mod tests;
