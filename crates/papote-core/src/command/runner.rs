//! The ports `papote.run_trimmed` runs through: one starts a program under the clean
//! environment and the core proxy ([`CommandRunner`]), one hands output to the bundled `rtk`
//! ([`Compactor`]). Implemented over `papote-process` and `papote-proxy` in `papote-server`,
//! faked in tests. The core decides what may run; these only do it.

use super::reach::NetworkJudge;
use crate::ids::WorkspaceSlug;
use crate::plugin::activity::Activity;
use crate::plugin::permissions::HostOs;
use async_trait::async_trait;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

/// One program to start. Everything here was checked by the core: the conversation's approval
/// level lets the program run, `path` is where it was found on `PATH` for this call, `cwd` lies
/// in the working folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRequest {
    /// The workspace, for the proxy credential and Activity.
    pub workspace: WorkspaceSlug,
    /// The program's name (`cargo`).
    pub program: String,
    /// Where it was found on `PATH` for this call, and runs from.
    pub path: PathBuf,
    /// The arguments, passed verbatim (never through a shell).
    pub args: Vec<String>,
    /// The working folder, absolute.
    pub cwd: PathBuf,
    /// `PATH` of the clean environment: the folder of this program, then those of the programs
    /// already run in the conversation.
    pub program_dirs: Vec<PathBuf>,
    /// What the command's proxy credential lets through: the conversation's level, with the
    /// workspace's Always deny list and what **Allow once** lent the turn.
    pub hosts: Arc<NetworkJudge>,
    /// After this the process tree is killed.
    pub timeout: Duration,
    /// Bytes kept of standard output, and apart of standard error; the rest is dropped.
    pub max_output: usize,
}

/// What a run produced.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CommandFinished {
    /// The real exit code; `None` when it was killed (the timeout) or the OS gave none.
    pub exit_code: Option<i32>,
    /// The timeout killed the tree.
    pub timed_out: bool,
    /// Standard output, read as UTF-8 (invalid bytes replaced).
    pub stdout: String,
    /// Standard error, likewise.
    pub stderr: String,
    /// Bytes of standard output and of standard error dropped past `max_output`.
    pub dropped: (u64, u64),
    /// Hosts the proxy refused this command's credential (the judge did not let them
    /// through), written as the network entry that names each (`https://host`,
    /// `http://host:8080`, `tcp://host:5432`), each once.
    pub refused_hosts: Vec<String>,
}

/// Why a run could not start or finish. The text goes to the model as the call's error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// The program found on `PATH` for this call was gone when it was started.
    #[error("program-missing: {name} is no longer at {path}")]
    ProgramMissing {
        /// The program's name.
        name: String,
        /// Where it was found.
        path: String,
    },
    /// The working folder does not exist or is not a folder.
    #[error("bad cwd: {0}")]
    BadCwd(String),
    /// The OS refused to start it, or reading it failed.
    #[error("the command could not run: {0}")]
    Failed(String),
}

/// Starts programs for the core's command tool.
#[async_trait]
pub trait CommandRunner: Send + Sync {
    /// Runs `request` to its end or its timeout. Dropping the future kills the process tree
    /// (`conversation.stop` does that by dropping it).
    async fn run(&self, request: CommandRequest) -> Result<CommandFinished, CommandError>;

    /// Reads a text file for `papote.trim_log`, at most `max_bytes` of it; the error text
    /// when it cannot be read or is refused. The core has checked `path` lexically only (it
    /// lies in `root`, the workspace's folder, with no `..` leaving it). The adapter must then
    /// refuse, before reading a byte, a `path` that is itself a symbolic link (or junction) and
    /// a `path` whose canonical form does not lie inside `root`'s canonical form: a link in the
    /// folder (a cloned repository's `ci.log` leading to `~/.aws/credentials`) must not bring
    /// a file from outside into the model's context, since this tool asks no card.
    async fn read_file(
        &self,
        path: PathBuf,
        root: PathBuf,
        max_bytes: usize,
    ) -> Result<String, String>;

    /// Logs a use to the workspace's Activity, under `papote`: each program run or refused.
    /// The hosts its commands reach are logged by the proxy itself.
    fn report(&self, activity: Activity);
}

/// Why `rtk` gave nothing usable.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CompactError {
    /// No `rtk` beside Papote, or it could not start.
    #[error("rtk unavailable ({0})")]
    Unavailable(String),
    /// It ran but failed (a crash, a non-zero exit, a timeout).
    #[error("rtk failed ({0})")]
    Failed(String),
}

/// The bundled `rtk`, run from Papote's own folder, never from `PATH`.
#[async_trait]
pub trait Compactor: Send + Sync {
    /// The text `rtk`'s filter `filter` (`cargo-test`) makes of `raw`, as it printed it.
    async fn compact(&self, filter: &str, raw: &str) -> Result<String, CompactError>;
}

/// The variables by which the person's real home folders reach a command, passed from the
/// server's own environment (decided 2026-11-18, wiki: Core tools and cards ›
/// `papote.run_trimmed`): rustup's `cargo`, git's config and npm/pnpm look there. Everything
/// else stays clean: `PATH` of the programs run (never the server's own, decided 2026-12-21),
/// a temporary folder per run, the proxy, and on Windows what a program needs to start
/// another through the shell ([`host_windows_shell`]).
pub const HOME_VARIABLES: [&str; 4] = ["HOME", "USERPROFILE", "APPDATA", "LOCALAPPDATA"];

/// [`HOME_VARIABLES`] as `lookup` (the server's environment) gives them, in that order; one
/// unset or empty is left out rather than passed empty.
pub fn host_homes(lookup: impl Fn(&str) -> Option<String>) -> Vec<(String, String)> {
    HOME_VARIABLES
        .iter()
        .filter_map(|name| {
            let value = lookup(name).filter(|v| !v.is_empty())?;
            Some(((*name).to_owned(), value))
        })
        .collect()
}

/// Windows' own `PATHEXT` when the variable is not set: what `cmd.exe` and `CreateProcess`
/// callers (Node's `child_process`, PowerShell) try after a name without extension.
pub const WINDOWS_DEFAULT_PATHEXT: &str = ".COM;.EXE;.BAT;.CMD";

/// What a command needs on Windows to start another program by name or through the shell,
/// as `lookup` (the server's environment) gives it; nothing on Unix:
///
/// - `PATHEXT`: the server's own, or [`WINDOWS_DEFAULT_PATHEXT`] when unset or empty. Without
///   it a child finds no `.cmd` shim (`pnpm.cmd`), and PowerShell makes it `.CPL` alone.
/// - `ComSpec`: the server's own, else `<SystemRoot>\System32\cmd.exe` when `SystemRoot` is
///   set; left out when neither is. Node's `child_process` and every `.cmd` start go through it.
///
/// Neither widens what the command reaches: `PATH` stays the folders of the programs run, and
/// `cmd.exe` is found by its full path, not by a search.
pub fn host_windows_shell(
    os: HostOs,
    lookup: impl Fn(&str) -> Option<String>,
) -> Vec<(String, String)> {
    if os != HostOs::Windows {
        return Vec::new();
    }
    let set = |name: &str| lookup(name).filter(|v| !v.is_empty());
    let pathext = set("PATHEXT").unwrap_or_else(|| WINDOWS_DEFAULT_PATHEXT.to_owned());
    let comspec = set("ComSpec").or_else(|| {
        let root = set("SystemRoot")?;
        Some(format!(
            r"{}\System32\cmd.exe",
            root.trim_end_matches(['\\', '/'])
        ))
    });
    let mut out = vec![("PATHEXT".to_owned(), pathext)];
    out.extend(comspec.map(|value| ("ComSpec".to_owned(), value)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn host_homes_passes_only_the_four_that_are_set() {
        let lookup = |name: &str| match name {
            "HOME" => Some("/home/benard".to_owned()),
            "APPDATA" => Some(String::new()),
            "LOCALAPPDATA" => Some("C:/Users/benard/AppData/Local".to_owned()),
            _ => Some("leaked".to_owned()).filter(|_| name == "PATH"),
        };
        assert_eq!(
            host_homes(lookup),
            [
                ("HOME".to_owned(), "/home/benard".to_owned()),
                (
                    "LOCALAPPDATA".to_owned(),
                    "C:/Users/benard/AppData/Local".to_owned()
                ),
            ]
        );
    }

    fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
        list.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    /// A lookup over `vars`, as the server's environment.
    fn among<'a>(vars: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
        move |name| {
            vars.iter()
                .find(|(k, _)| *k == name)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    #[test]
    fn windows_shell_passes_the_servers_own_values() {
        let vars = [
            ("PATHEXT", ".COM;.EXE;.BAT;.CMD;.PY"),
            ("ComSpec", r"D:\Tools\cmd.exe"),
            ("SystemRoot", r"C:\Windows"),
            ("PATH", r"C:\leaked"),
        ];
        assert_eq!(
            host_windows_shell(HostOs::Windows, among(&vars)),
            pairs(&[
                ("PATHEXT", ".COM;.EXE;.BAT;.CMD;.PY"),
                ("ComSpec", r"D:\Tools\cmd.exe"),
            ])
        );
    }

    #[test]
    fn windows_shell_defaults_pathext_and_finds_cmd_under_system_root() {
        // Unset, and set but empty: both read as absent.
        for vars in [
            vec![("SystemRoot", r"C:\Windows")],
            vec![
                ("PATHEXT", ""),
                ("ComSpec", ""),
                ("SystemRoot", r"C:\Windows\"),
            ],
        ] {
            assert_eq!(
                host_windows_shell(HostOs::Windows, among(&vars)),
                pairs(&[
                    ("PATHEXT", WINDOWS_DEFAULT_PATHEXT),
                    ("ComSpec", r"C:\Windows\System32\cmd.exe"),
                ])
            );
        }
    }

    #[test]
    fn windows_shell_leaves_comspec_out_when_nothing_tells_where_cmd_is() {
        for vars in [vec![], vec![("ComSpec", ""), ("SystemRoot", "")]] {
            assert_eq!(
                host_windows_shell(HostOs::Windows, among(&vars)),
                pairs(&[("PATHEXT", WINDOWS_DEFAULT_PATHEXT)])
            );
        }
    }

    #[test]
    fn windows_shell_is_nothing_on_unix() {
        let vars = [
            ("PATHEXT", ".EXE"),
            ("ComSpec", "cmd"),
            ("SystemRoot", "/windows"),
        ];
        assert_eq!(host_windows_shell(HostOs::Unix, among(&vars)), []);
    }
}
