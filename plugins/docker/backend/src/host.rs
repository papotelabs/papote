//! What the plugin needs from its host: running the container program (`docker` or `podman`,
//! granted by name) to its end or in the background, and the real folder `/workspace` names, for
//! `std::fs`. The component implements it over the SDK (`lib.rs`); the tests over a fake engine.

use std::path::PathBuf;

pub use papote_plugin_sdk::programs::{RunError, RunOutput};

/// The folder the workspace is mounted at in the component.
pub const WORKSPACE: &str = "/workspace";

/// One run of the program: everything after its name; `cwd` by its name in the component.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Run {
    pub program: String,
    pub args: Vec<String>,
    pub cwd: String,
    pub timeout_ms: u32,
}

/// How a background program ended, with all it printed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ended {
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub killed: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

pub trait Host {
    /// The engine every run talks to (`DOCKER_HOST`), once one answered; `None`: the program's
    /// default. A program run by a plugin has an empty home, so it cannot read the person's
    /// Docker contexts (`~/.docker`): [`crate::engine::run`] finds Docker Desktop's engine itself.
    fn docker_host(&self) -> Option<String>;
    fn set_docker_host(&mut self, host: Option<String>);
    /// Runs a granted program to its end. `${workspace}` in an argument is replaced by the runner
    /// with the workspace folder's host path.
    fn run(&mut self, run: &Run) -> Result<RunOutput, RunError>;
    /// The folder `/workspace` is, for `std::fs`.
    fn root(&self) -> PathBuf;
    /// Starts a program in the background; a handle for [`Host::poll`] and [`Host::kill`].
    fn spawn(&mut self, run: &Run) -> Result<u64, RunError>;
    /// As [`Host::spawn`], with `stdin` written to the program's input, which is then closed.
    fn spawn_with_stdin(&mut self, run: &Run, stdin: &[u8]) -> Result<u64, RunError>;
    /// The end of what it printed so far (stdout, stderr), at most `max` bytes of each, without
    /// waiting.
    fn output(&mut self, handle: u64, max: usize) -> (Vec<u8>, Vec<u8>);
    /// `Some` once it has ended (the handle is then forgotten), `None` while it runs.
    fn poll(&mut self, handle: u64) -> Option<Ended>;
    /// Kills it and forgets it: a later [`Host::poll`] answers it killed.
    fn kill(&mut self, handle: u64);
    /// Milliseconds on a clock that only goes forward: the call's time budget is counted on it.
    fn now_ms(&self) -> u64;
    /// The instant on [`Host::now_ms`]'s clock by which the call under way must have answered;
    /// [`crate::engine::run`] gives each program at most the time left. `None`: no budget.
    fn deadline(&self) -> Option<u64>;
    fn set_deadline(&mut self, at: Option<u64>);
}
