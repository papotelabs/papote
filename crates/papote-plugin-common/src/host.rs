//! What a plugin needs from the runner, as traits, so its logic runs natively in tests against
//! a fake server: running a program to its end, spawning one with pipes, and reading the
//! workspace's files. The component's side is in each plugin's `lib.rs`.

use papote_plugin_sdk::programs::{Request, RunError, RunOutput};

/// The runner, seen from the plugin.
pub trait Host {
    /// Runs a granted program to its end.
    fn run(&mut self, request: &Request) -> Result<RunOutput, RunError>;
    /// Starts a granted program with its standard streams as pipes.
    fn spawn(&mut self, request: &Request) -> Result<Box<dyn Pipe>, RunError>;
    /// A file of the workspace as text, by its path relative to the workspace folder.
    fn read(&self, path: &str) -> Result<String, String>;
    /// Whether a file of the workspace exists, by its relative path.
    fn exists(&self, path: &str) -> bool;
    /// A variable of the component's own environment, as the sandbox gives it; `None` when unset.
    fn env(&self, _name: &str) -> Option<String> {
        None
    }
    /// One source file of the workspace, relative, that a server which finds projects from the
    /// files it has open can be given first (see [`Server::prepare_symbol_search`](crate::server::Server::prepare_symbol_search)).
    /// `None` when there is none, or when the server needs no such file.
    fn project_file(&self) -> Option<String> {
        None
    }
}

/// A running program's pipes.
pub trait Pipe {
    /// Writes all of `bytes` to its standard input.
    fn write(&mut self, bytes: &[u8]) -> Result<(), String>;
    /// Up to `max` bytes of its standard output, waiting at most `wait_ms` for some: empty when
    /// none came, `None` at the end of the stream.
    fn read(&mut self, max: u32, wait_ms: u32) -> Option<Vec<u8>>;
    /// What its standard error holds now, without waiting. Read on every pump, so a chatty
    /// server never blocks on a full pipe.
    fn drain_stderr(&mut self) -> Vec<u8>;
    /// Whether it has ended.
    fn ended(&mut self) -> bool;
    /// Kills its whole tree.
    fn kill(&mut self);
}
