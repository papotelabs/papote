//! The ports `papote.run_trimmed` runs through: one starts a granted program under the clean
//! environment and the core proxy ([`CommandRunner`]), one hands output to the bundled `rtk`
//! ([`Compactor`]). Implemented over `papote-process` and `papote-proxy` in `papote-server`,
//! faked in tests. The core decides what may run; these only do it.

use crate::ids::WorkspaceSlug;
use crate::plugin::activity::Activity;
use async_trait::async_trait;
use std::path::PathBuf;
use std::time::Duration;

/// One program to start. Everything here was checked by the core: the program is granted (or
/// lent for the turn), `path` is where the grant recorded it, `cwd` lies in the working folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandRequest {
    /// The workspace, for the proxy credential and Activity.
    pub workspace: WorkspaceSlug,
    /// The granted name (`cargo`).
    pub program: String,
    /// Where it runs from.
    pub path: PathBuf,
    /// The arguments, passed verbatim (never through a shell).
    pub args: Vec<String>,
    /// The working folder, absolute.
    pub cwd: PathBuf,
    /// `PATH` of the clean environment: the folders of every program granted or lent.
    pub program_dirs: Vec<PathBuf>,
    /// The hosts the command's proxy credential allows (grant entries).
    pub network: Vec<String>,
    /// The core grant's Blocked items: a `*.` entry of `network` refuses the hosts they name
    /// ([`crate::plugin::sandbox::guarded_entry`]), as [`super::grant::CoreGrant::decide`]
    /// answers, since the proxy reads the entries only.
    pub blocked: Vec<crate::permission_items::Item>,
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
    /// Hosts the proxy refused this command's credential, written as the grant entry that
    /// would allow each (`https://host`, `http://host:8080`, `tcp://host:5432`), each once.
    pub refused_hosts: Vec<String>,
}

/// Why a run could not start or finish. The text goes to the model as the call's error.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CommandError {
    /// The recorded path holds no program any more.
    #[error("program-missing: {name} is no longer at {path}")]
    ProgramMissing {
        /// The granted name.
        name: String,
        /// The recorded path.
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
/// else stays clean: `PATH` of the granted programs, a temporary folder per run, the proxy.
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
}
