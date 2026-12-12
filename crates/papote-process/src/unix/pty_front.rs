//! What runs in front of a terminal's program on Unix: the terminal's foreground process
//! group, when it is not the program's.
//!
//! The program leads its session and its group (`setsid`). A shell with job control puts each
//! command line in a group of its own and gives it the terminal (`tcsetpgrp`) while it runs,
//! then takes the terminal back at its prompt; so the terminal's foreground group differs from
//! the program's exactly while a command runs in front. A shell without job control runs its
//! commands in its own group, and they are not seen.

use crate::pty::ForegroundProcess;
use std::io;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::Weak;

/// Looks at a terminal's foreground group, without keeping the terminal open.
#[derive(Debug, Clone)]
pub(crate) struct Probe {
    master: Weak<OwnedFd>,
    group: libc::pid_t,
}

impl Probe {
    pub(crate) fn new(master: Weak<OwnedFd>, group: libc::pid_t) -> Self {
        Self { master, group }
    }

    /// The foreground group's leader when it is not the program's group; none once the
    /// terminal is gone or no process holds it.
    pub(crate) fn foreground(&self) -> io::Result<Vec<ForegroundProcess>> {
        let Some(master) = self.master.upgrade() else {
            return Ok(Vec::new());
        };
        // SAFETY: the master is open while `master` is held; the call takes no pointer.
        let front = unsafe { libc::tcgetpgrp(master.as_raw_fd()) };
        drop(master);
        if front <= 0 || front == self.group {
            // No foreground group (nobody holds the terminal any more) is no error either.
            return Ok(Vec::new());
        }
        let pid = u32::try_from(front).map_err(io::Error::other)?;
        Ok(vec![ForegroundProcess {
            pid,
            name: name(pid),
        }])
    }
}

/// The program name of process `pid`: `/proc/<pid>/comm` on Linux (at most 15 bytes, the
/// kernel's cut), none elsewhere or once it has gone.
fn name(pid: u32) -> Option<String> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    let comm = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
    let comm = comm.trim_end();
    (!comm.is_empty()).then(|| comm.to_owned())
}
