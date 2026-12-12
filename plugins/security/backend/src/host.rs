//! What the plugin needs from its host: running `git` (the runner's `papote:plugin/process`) and
//! the real folder `/workspace` names, for `std::fs`. The component implements it over the SDK's
//! `programs::run` (`lib.rs`), where `/workspace` is the pre-open itself; the tests implement it
//! natively over a temporary folder.

use std::path::PathBuf;

use serde_json::Value;

pub use papote_plugin_sdk::programs::{RunError, RunOutput};

/// One run of git: everything after `git`, the folder by its name in the component.
pub struct Run<'a> {
    pub args: &'a [String],
    pub cwd: &'a str,
    pub env: &'a [(String, String)],
    /// Written to git's standard input, then closed: lists of commits too long for a command line.
    pub stdin: Option<&'a [u8]>,
    pub timeout_ms: u32,
}

/// A program to start in the background: a scanner or an audit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spawn {
    /// The granted name, never a path.
    pub program: String,
    pub args: Vec<String>,
    /// By its name in the component (`/workspace/web`).
    pub cwd: String,
    pub timeout_ms: u32,
}

/// A scanner's standard output kept at most: a report past it is not read (`overflowed`). Parsing
/// a report costs a few times its size, and the component has 256 MiB in all.
pub const MAX_STDOUT: usize = 16 * 1024 * 1024;
/// A scanner's standard error kept at most: only its first line and a few signs are read.
pub const MAX_STDERR: usize = 256 * 1024;

/// How a background program ended, with all it printed (kept in memory only: a scanner's output
/// may hold a secret).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ended {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub killed: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Its standard output passed [`MAX_STDOUT`]: what was kept is cut, so it is not read.
    pub overflowed: bool,
}

/// Appends `bytes` to `kept`, at most `max` in all; true when some were dropped.
pub fn keep(kept: &mut Vec<u8>, bytes: &[u8], max: usize) -> bool {
    let room = max.saturating_sub(kept.len());
    kept.extend_from_slice(&bytes[..bytes.len().min(room)]);
    bytes.len() > room
}

pub trait Host {
    /// Runs the granted program `git`. `${workspace}` in an argument is replaced by the runner
    /// with the workspace folder's host path.
    fn git(&mut self, run: &Run) -> Result<RunOutput, RunError>;
    /// The folder `/workspace` is, for `std::fs`: `/workspace` itself in the component.
    fn root(&self) -> PathBuf;
    /// The plugin's own folder `/data`, for `std::fs`; a program's argument names it `${data}`.
    fn data(&self) -> PathBuf {
        PathBuf::from("/data")
    }
    /// Runs a program to its end (a quick probe: `gitleaks version`).
    fn run(&mut self, spawn: &Spawn) -> Result<Ended, RunError>;
    /// Starts a program in the background; answers a handle for [`Host::poll`] and [`Host::kill`].
    fn spawn(&mut self, spawn: &Spawn) -> Result<u64, RunError>;
    /// Reads what the program printed since, without waiting; `Some` once it has ended (the
    /// handle is then forgotten), `None` while it runs. An unknown handle has ended, killed.
    fn poll(&mut self, handle: u64) -> Option<Ended>;
    /// Kills the program's whole tree.
    fn kill(&mut self, handle: u64);
    /// Calls the slot `security.container` with `args` (`{ op, … }`, see `container.rs`) and answers
    /// what the Docker plugin answered; `Err` with a sentence when it cannot be called (not added,
    /// off) or says it failed.
    fn container(&mut self, args: Value) -> Result<Value, String>;
}
