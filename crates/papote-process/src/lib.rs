//! Every process Papote starts goes through this crate (wiki: Plugin runtime, Process lifecycle).
//!
//! Why one crate: process groups and `taskkill` handled in many places leak children
//! and unbounded output. Here every spawn gets the same guarantees:
//!
//! - **Tree kill.** On Windows the child is put in a Job object created with
//!   kill-on-job-close; on Unix it leads its own process group. Killing a [`Supervised`] kills
//!   everything it started.
//! - **Kill on drop, and on our own death.** Dropping a [`Supervised`] kills its tree. On
//!   Windows the job handle is held only by this process, so when it dies, even by a crash,
//!   the OS closes the handle and the job's processes die with it.
//! - **No console window** on Windows: a GUI app starting a console program would otherwise
//!   flash one.
//! - **Timeouts and output caps** for programs run to completion ([`run`]).
//! - **Run folders** named by their owner, so a crashed owner's leftovers can be swept
//!   ([`run_folders`]).
//! - **Pseudo-terminals** for programs that need one, with the same tree kill ([`pty`]).
//!
//! The guard test in `papote-guards` refuses raw process spawns anywhere else.

mod child;
mod pipes;
pub mod pty;
mod run;
pub mod run_folders;
mod spec;
#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "openpty, ioctl and pre_exec have no safe wrapper; each block says why it holds"
)]
mod unix;
#[cfg(windows)]
#[allow(
    unsafe_code,
    reason = "CreateProcessW with an inherited descriptor table has no safe wrapper; each block says why it holds"
)]
mod windows;

pub use child::{Supervised, spawn};
pub use run::{Finished, Limits, OUTPUT_GRACE, run, run_with_input};
pub use spec::{Flow, Io, MAX_PIPE_FD, Spec};

/// The handles of a started process's standard streams, re-exported so callers need no
/// direct dependency on the runtime's process module.
pub use tokio::process::{ChildStderr, ChildStdin, ChildStdout};

/// Why a process could not be started or waited for.
#[derive(Debug, thiserror::Error)]
pub enum ProcessError {
    /// The OS refused to start it (missing program, no permission, …).
    #[error("could not start {program}: {source}")]
    Spawn {
        /// The program, as given.
        program: String,
        /// The OS error.
        source: std::io::Error,
    },
    /// Waiting for, reading from or killing the process failed.
    #[error("process I/O failed: {0}")]
    Io(#[from] std::io::Error),
}
