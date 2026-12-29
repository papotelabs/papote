//! A program on a pseudo-terminal, for the Terminal plugin's sessions (wiki: Terminal plugin,
//! Where the PTY lives).
//!
//! Why here: a shell started on pipes is not a terminal (no prompt, no full-screen program),
//! and every spawn of Papote goes through this crate for tree kill and kill on our own death.
//! A terminal's program gets the same: on Windows it runs on a ConPTY pseudoconsole and starts
//! suspended inside a kill-on-close Job object, so nothing it starts escapes the kill; on Unix
//! it runs on an `openpty` terminal, leading a session and a process group of its own with the
//! terminal as its controlling terminal, and a kill reaches its group.
//!
//! The API is the same on both.

#[cfg(unix)]
use crate::unix::pty as sys;
#[cfg(unix)]
use crate::unix::pty_front as sys_front;
#[cfg(windows)]
use crate::windows::pty as sys;
#[cfg(windows)]
use crate::windows::pty_front as sys_front;
use crate::{Io, ProcessError, Spec, pipes};
use std::io;
use std::pin::Pin;
use std::process::ExitStatus;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// A terminal's size in character cells. Each side is 1 to 32767 (the console's `i16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PtySize {
    /// Columns: characters on a line.
    pub cols: u16,
    /// Rows: lines on the screen.
    pub rows: u16,
}

/// A program running on a pseudo-terminal, and the tree under it. Dropping it kills the tree
/// (on Unix, the program's process group); so does the death of this process on Windows (as
/// for [`crate::Supervised`]). On Unix the death of this process closes the terminal, and the
/// program, losing it, gets `SIGHUP`.
///
/// Its output is read with [`Pty::take_reader`], its input written with [`Pty::take_writer`].
/// Read the output steadily: a terminal whose output is not read stops its program once the
/// pipe is full.
#[derive(Debug)]
pub struct Pty {
    child: sys::RawPty,
    program: String,
}

/// Starts `spec`'s program, arguments, environment and folder on a new pseudo-terminal of
/// `size`. The terminal is the program's three streams: a spec that sets a stream or asks for
/// an extra pipe is refused, as is a side of `size` out of range. On Windows a batch file
/// (`.bat`, `.cmd`) is refused too: the command line is this crate's, which does not quote
/// for `cmd.exe`.
///
/// The program sees a terminal: no `TERM` is set for it here (the caller's profile chooses
/// one), and on Windows it gets the console's own VT output.
pub fn spawn(spec: &Spec, size: PtySize) -> Result<Pty, ProcessError> {
    let program = spec.program.display().to_string();
    let failed = |source| ProcessError::Spawn {
        program: program.clone(),
        source,
    };
    check(spec).map_err(failed)?;
    let child = sys::spawn(spec, size).map_err(failed)?;
    Ok(Pty { child, program })
}

impl Pty {
    /// The OS process id of the program, while it runs.
    pub fn id(&self) -> Option<u32> {
        self.child.id()
    }

    /// The program it runs, for messages.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// Takes the terminal's output (once): what the program writes, with the terminal's
    /// escape sequences. It reaches the end of file once the program has exited and the
    /// terminal has written its last bytes; on Windows a tree whose direct child has exited
    /// loses its terminal at that moment; on Unix the end comes once every process holding the
    /// terminal has closed it.
    pub fn take_reader(&mut self) -> Option<PtyReader> {
        let file = self.child.output_mut().take()?;
        Some(PtyReader(pipes::into_async(file)))
    }

    /// Takes the terminal's input (once): bytes as typed keys, `\r` for Enter. Flush after
    /// writing: writes go through the runtime's blocking pool.
    pub fn take_writer(&mut self) -> Option<PtyWriter> {
        let file = self.child.input_mut().take()?;
        Some(PtyWriter(pipes::into_async(file)))
    }

    /// Gives the terminal a new size; the program is told (`SIGWINCH`, or the console's
    /// buffer change on Windows) and the terminal repaints. Fails once the program has ended.
    pub fn resize(&self, size: PtySize) -> Result<(), ProcessError> {
        Ok(self.child.resize(size)?)
    }

    /// Hangs the terminal up, as closing a terminal window does, without waiting: the program
    /// may save and leave (a shell passes it on to its jobs), where [`Pty::kill`] gives it no
    /// chance. On Windows the pseudoconsole closes, so its programs get `CTRL_CLOSE_EVENT`
    /// and the output ends; on Unix the program's process group gets `SIGHUP`. A program
    /// that ignores it keeps running: follow with [`Pty::kill`] after a grace period. Nothing
    /// happens once the program has ended.
    pub fn hangup(&self) -> Result<(), ProcessError> {
        Ok(self.child.hangup()?)
    }

    /// Whether the program has exited, without waiting.
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>, ProcessError> {
        Ok(self.child.try_wait()?)
    }

    /// Waits for the program to exit. Cancel-safe: dropping the future leaves it running.
    pub async fn wait(&mut self) -> Result<ExitStatus, ProcessError> {
        Ok(self.child.wait().await?)
    }

    /// Kills the whole tree and waits for the program to be gone.
    pub async fn kill(&mut self) -> Result<(), ProcessError> {
        Ok(self.child.kill().await?)
    }

    /// A probe of what runs in front of the program ([`PtyProbe::foreground`]), to keep apart
    /// from the `Pty`: it does not keep the terminal alive, so the `Pty` may be owned by a task
    /// that is busy waiting while the probe is asked from elsewhere.
    pub fn probe(&self) -> PtyProbe {
        PtyProbe(self.child.probe())
    }

    /// The platform side, for the tests proving its guarantees.
    #[cfg(all(test, windows))]
    pub(crate) fn raw(&self) -> &sys::RawPty {
        &self.child
    }
}

/// Looks at what runs in a terminal, for "is the shell busy" (the Terminal plugin asks before
/// closing a session with a running program). Cheap to clone; it holds the terminal weakly, so
/// once the [`Pty`] is dropped it finds nothing.
#[derive(Debug, Clone)]
pub struct PtyProbe(sys_front::Probe);

/// A process running in front of a terminal's program: what the person would be stopping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ForegroundProcess {
    /// Its OS process id (on Unix, the id of its process group, whose leader it is).
    pub pid: u32,
    /// Its file name (`ping.exe`, `sleep`), when the system tells it.
    pub name: Option<String>,
}

impl PtyProbe {
    /// The processes in front of the program: empty when it is at its prompt or has ended,
    /// and on Windows also while the shell runs a command of its own (below). A few system
    /// calls (on Windows a snapshot of every process, some milliseconds): call it off the
    /// async runtime's workers (`spawn_blocking`).
    ///
    /// - **Windows:** every process of the terminal's Job object except the program (and a
    ///   launcher's real shell, as Git Bash's `bin\bash.exe` starting `usr\bin\bash.exe`),
    ///   background ones (`start /b`) included: a console has no foreground group. Console hosts
    ///   and WSL's `wslhost.exe` are helpers, not programs. A WSL profile shows nothing of
    ///   the Linux side (its programs are not Windows processes), nor does a shell running
    ///   its own command (PowerShell's `Start-Sleep`, cmd's `pause`): empty is no proof of
    ///   idleness there, and the terminal session's busy check also reads the screen.
    /// - **Unix:** the terminal's foreground process group (`tcgetpgrp`) when it is not the
    ///   program's own. A shell with job control (an interactive bash, zsh, dash) gives each
    ///   command a group; a shell without it (`sh -c`, or job control off) runs its commands in
    ///   its own group, and they are not seen. The name is read from `/proc` (Linux only).
    pub fn foreground(&self) -> Result<Vec<ForegroundProcess>, ProcessError> {
        Ok(self.0.foreground()?)
    }
}

/// The terminal's output ([`Pty::take_reader`]).
#[derive(Debug)]
pub struct PtyReader(tokio::fs::File);

/// The terminal's input ([`Pty::take_writer`]).
#[derive(Debug)]
pub struct PtyWriter(tokio::fs::File);

impl AsyncRead for PtyReader {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let read = Pin::new(&mut self.0).poll_read(cx, buf);
        // Linux answers a read of the master with EIO once no process holds the terminal: that
        // is its end of file.
        #[cfg(unix)]
        if let Poll::Ready(Err(e)) = &read
            && e.raw_os_error() == Some(libc::EIO)
        {
            return Poll::Ready(Ok(()));
        }
        read
    }
}

impl AsyncWrite for PtyWriter {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        Pin::new(&mut self.0).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.0).poll_shutdown(cx)
    }
}

/// A spec with streams or extra pipes cannot run on a terminal: its streams are the terminal.
fn check(spec: &Spec) -> io::Result<()> {
    let streams = [spec.stdin, spec.stdout, spec.stderr];
    if streams.iter().all(|s| *s == Io::Null) && spec.pipes.is_empty() {
        Ok(())
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "a program on a terminal has the terminal as its streams: leave them and the extra \
             pipes unset",
        ))
    }
}
