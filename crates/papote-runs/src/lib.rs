//! The core of the Runner plugin (wiki: Runner plugin, Where the processes live; Runs; Logs
//! and history): the runs of a workspace's scripts, held by the core and not by the plugin, so
//! a run outlives the plugin's process (its idle stop, a Reload, a crash).
//!
//! A run is one start of a script: one process tree (a Job object on Windows, a process group
//! on Unix, through `papote-process`), started with the person's environment, in a folder of
//! the workspace, with standard input closed. Two tasks read its two pipes into a bounded ring
//! of chunks ([`Chunk`]), in the order of arrival, which a reader reads from a cursor and
//! resumes ([`Run::read`]). A third waits for the exit or a stop and sets the final state
//! ([`RunState`]).
//!
//! The host capability `run` that lends this to the plugin, and who may do what, are not here
//! (build step 3). This crate never spawns a process except through `papote-process`.

// Makes the checkout a build input: see PAPOTE_CHECKOUT in .cargo/config.toml.
const _: Option<&str> = option_env!("PAPOTE_CHECKOUT");

mod decode;
mod env;
mod place;
mod ring;
mod run;
mod state;
mod table;

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_close;
#[cfg(test)]
mod tests_under;

pub use env::{MAX_ENV_VALUE_BYTES, check_env_entry, run_env};
pub use papote_core::ids::ScriptRunId;
pub use place::{is_within, resolve_cwd, resolve_program};
pub use ring::{Chunk, LogRead, Stream};
pub use run::{Run, STOP_GRACE};
pub use state::{Owner, RunInfo, RunState, StoppedBy};
pub use table::{NewRun, Runs};

use std::ops::RangeInclusive;

/// The range of `maxRuns`: live runs in one workspace.
pub const MAX_RUNS: RangeInclusive<usize> = 1..=32;
/// The range of the log ring of a run, in bytes (`logRingMiB`: 1 to 64 MiB).
pub const RING_BYTES: RangeInclusive<usize> = 1024 * 1024..=64 * 1024 * 1024;
/// The longest script name, in characters.
pub const MAX_SCRIPT_NAME_CHARS: usize = 60;

/// The plugin's settings that bound runs, read at each start: a change applies to the runs
/// started after it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Live runs at once in the workspace (`maxRuns`).
    pub max_runs: usize,
    /// The log ring of each run, in bytes (`logRingMiB`).
    pub ring_bytes: usize,
}

impl Default for Limits {
    /// The settings' defaults: 8 runs, 8 MiB.
    fn default() -> Self {
        Self {
            max_runs: 8,
            ring_bytes: 8 * 1024 * 1024,
        }
    }
}

impl Limits {
    /// Each value brought into its range: a settings file is the person's to edit.
    pub fn clamped(self) -> Self {
        let clamp = |n: usize, r: RangeInclusive<usize>| n.clamp(*r.start(), *r.end());
        Self {
            max_runs: clamp(self.max_runs, MAX_RUNS),
            ring_bytes: clamp(self.ring_bytes, RING_BYTES),
        }
    }
}

/// Why a run could not be started or used. Each says why in a sentence the plugin can show
/// the person as it is (wiki: Runner plugin, Runs, "Failures at start come back as text").
#[derive(Debug, thiserror::Error)]
pub enum RunError {
    /// The workspace has `maxRuns` live runs already.
    #[error("this workspace already has {max} runs going, the most it may have")]
    Limit {
        /// The limit.
        max: usize,
    },
    /// The script already has a live run.
    #[error("{script} is already running, as {run}")]
    AlreadyRunning {
        /// The script.
        script: String,
        /// Its live run.
        run: ScriptRunId,
    },
    /// The script is being started by another request.
    #[error("{0} is being started")]
    Starting(String),
    /// No run of that id in this workspace.
    #[error("no run {0}")]
    NotFound(ScriptRunId),
    /// A live run was asked to be forgotten.
    #[error("the run {0} is still going: stop it first")]
    Live(ScriptRunId),
    /// A script name that is empty or too long.
    #[error("a script name has 1 to 60 characters; {0:?} has not")]
    BadScript(String),
    /// The script has no program.
    #[error("the script has no command to run")]
    EmptyCommand,
    /// A script `env` entry the wiki does not allow.
    #[error("the environment variable {name:?} is refused: {reason}")]
    BadEnv {
        /// The variable's name.
        name: String,
        /// Why.
        reason: &'static str,
    },
    /// The folder leads out of the workspace.
    #[error("the folder {0} is outside the workspace")]
    CwdOutside(String),
    /// The folder does not exist, or is not a folder.
    #[error("the folder {0} does not exist")]
    CwdMissing(String),
    /// The workspace folder is not a local path.
    #[error(
        "the workspace folder {0} is not on this computer's disks: runs start only in a local folder"
    )]
    NotLocal(String),
    /// A bare program name not found in the run's `PATH`.
    #[error("{0} was not found on your PATH")]
    NotOnPath(String),
    /// A program given with a folder that is not there.
    #[error("{0} was not found")]
    ProgramMissing(String),
    /// The start was abandoned (the server is shutting down).
    #[error("the start was cancelled")]
    Cancelled,
    /// The OS refused to start it, or a `.cmd` launcher was given an argument `cmd.exe` would
    /// read as a command ([`papote_process::ProcessError::BatchArgument`]).
    #[error(transparent)]
    Process(#[from] papote_process::ProcessError),
}
