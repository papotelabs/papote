//! A program on a pseudo-terminal from `openpty`, started by `process-wrap` as the other
//! children of this crate are.
//!
//! The program leads a new session (`setsid`, by `process-wrap`'s `ProcessSession`), so it
//! also leads a new process group, and takes the terminal as its controlling terminal
//! (`TIOCSCTTY`, between fork and exec). Its tree is killed as a [`crate::Supervised`]'s is: a
//! `SIGKILL` to the process group.
//!
//! What a group kill does not reach: an interactive shell with job control puts each job in a
//! group of its own, in the same session. Those get `SIGHUP` from the kernel when the shell, the
//! session's controlling process, dies (the foreground job, and stopped jobs left orphaned); a
//! job that ignores `SIGHUP` (`nohup`) outlives the kill.

use super::spawn_lock;
use crate::Spec;
use crate::child::configure;
use crate::pty::PtySize;
use process_wrap::tokio::{ChildWrapper, CommandWrap, CommandWrapper, KillOnDrop, ProcessSession};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;

/// A child on a terminal: the child (whose group a kill reaches), this process's end of the
/// terminal (the master, kept for resizes), and two copies of it to read and write.
#[derive(Debug)]
pub(crate) struct RawPty {
    child: Box<dyn ChildWrapper>,
    /// Shared only with [`super::pty_front::Probe`]s, which hold it weakly.
    master: Arc<OwnedFd>,
    /// The program's process group: its pid, as it leads its own.
    group: libc::pid_t,
    exit: Option<ExitStatus>,
    input: Option<File>,
    output: Option<File>,
}

/// Starts `spec`'s program on a new terminal of `size`.
pub(crate) fn spawn(spec: &Spec, size: PtySize) -> io::Result<RawPty> {
    let size = winsize(size)?;
    let (master, terminal) = open(size)?;
    // The program's three streams; `std` puts them at 0, 1 and 2 before `TIOCSCTTY` runs on 0.
    let streams = [
        terminal.try_clone()?,
        terminal.try_clone()?,
        terminal.try_clone()?,
    ];
    let mut command = CommandWrap::with_new(&spec.program, |c| {
        configure(c, spec);
        let [stdin, stdout, stderr] = streams;
        c.stdin(Stdio::from(stdin))
            .stdout(Stdio::from(stdout))
            .stderr(Stdio::from(stderr));
    });
    // In this order: `setsid` must come before `TIOCSCTTY`, which needs a session leader.
    command
        .wrap(KillOnDrop)
        .wrap(ProcessSession)
        .wrap(ControllingTerminal);
    let child = {
        let _lock = spawn_lock();
        command.spawn()?
    };
    // The command holds the copies of the terminal given to the child: they close here, as
    // does ours, so the program's tree holds the only ones and the reader gets its end.
    drop(command);
    drop(terminal);
    let output = File::from(master.try_clone()?);
    let input = File::from(master.try_clone()?);
    let group = child
        .id()
        .and_then(|pid| libc::pid_t::try_from(pid).ok())
        .unwrap_or(0);
    Ok(RawPty {
        child,
        master: Arc::new(master),
        group,
        exit: None,
        input: Some(input),
        output: Some(output),
    })
}

/// Opens a terminal of `size`: its master (ours) and its other side (the program's), both
/// close-on-exec before any other spawn of this crate can fork.
fn open(mut size: libc::winsize) -> io::Result<(OwnedFd, OwnedFd)> {
    let _lock = spawn_lock();
    let (mut master, mut terminal) = (-1, -1);
    // SAFETY: both out-pointers are valid places to write; no name is asked for and no
    // termios given (the kernel's defaults); `size` lives for the call.
    let opened = unsafe {
        libc::openpty(
            &mut master,
            &mut terminal,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &raw mut size, // `*mut` on macOS, `*const` on Linux: a raw pointer fits both
        )
    };
    if opened < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: openpty succeeded: both descriptors are new and owned by nobody else.
    let (master, terminal) =
        unsafe { (OwnedFd::from_raw_fd(master), OwnedFd::from_raw_fd(terminal)) };
    close_on_exec(&master)?;
    close_on_exec(&terminal)?;
    Ok((master, terminal))
}

fn close_on_exec(fd: &OwnedFd) -> io::Result<()> {
    // SAFETY: the descriptor is open for the call; F_SETFD takes an int flag.
    if unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

/// The signals a terminal sends (its keys, its hang-up, its resize) and those a shell's job
/// control relies on, set back to their default action in the program.
///
/// A signal this process **ignores** stays ignored across `exec` (a handled one is reset): a
/// server started by `nohup`, or as a background job of a script, ignores `SIGINT`, and so then
/// did the terminal's shell and everything it ran, so Ctrl C stopped nothing (*verified*
/// 2026-12-04 in Docker: `sleep` under `trap "" INT` ran on through `^C`). The standard library
/// resets only the signal mask and `SIGPIPE`.
const TERMINAL_SIGNALS: [libc::c_int; 9] = [
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGTSTP,
    libc::SIGTTIN,
    libc::SIGTTOU,
    libc::SIGCHLD,
    libc::SIGWINCH,
];

/// Makes the program's standard input, the terminal, its controlling terminal, and gives it the
/// [`TERMINAL_SIGNALS`] at their default. Registered after `ProcessSession`, so it runs after
/// `setsid` in the child.
#[derive(Debug, Clone, Copy)]
struct ControllingTerminal;

impl CommandWrapper for ControllingTerminal {
    fn pre_spawn(
        &mut self,
        command: &mut tokio::process::Command,
        _core: &CommandWrap,
    ) -> io::Result<()> {
        // SAFETY: the closure runs between fork and exec and makes only async-signal-safe calls
        // (`ioctl`, `sigaction`), allocating nothing (an OS error is a code, not an
        // allocation; the signals are a constant). The zeroed `sigaction` is `SIG_DFL` with an
        // empty mask and no flags, and lives for each call.
        unsafe {
            command.pre_exec(|| {
                if libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                    return Err(io::Error::last_os_error());
                }
                let mut default: libc::sigaction = std::mem::zeroed();
                default.sa_sigaction = libc::SIG_DFL;
                for signal in TERMINAL_SIGNALS {
                    if libc::sigaction(signal, &default, std::ptr::null_mut()) < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            });
        }
        Ok(())
    }
}

impl RawPty {
    pub(crate) fn id(&self) -> Option<u32> {
        self.exit.is_none().then(|| self.child.id()).flatten()
    }

    /// What looks at the terminal's foreground group without keeping it open.
    pub(crate) fn probe(&self) -> super::pty_front::Probe {
        super::pty_front::Probe::new(Arc::downgrade(&self.master), self.group)
    }

    pub(crate) fn output_mut(&mut self) -> &mut Option<File> {
        &mut self.output
    }

    pub(crate) fn input_mut(&mut self) -> &mut Option<File> {
        &mut self.input
    }

    /// Sets the terminal's size; the kernel sends `SIGWINCH` to its foreground group. Refused
    /// once the program is seen to have exited, as on Windows, where the console is gone then.
    pub(crate) fn resize(&self, size: PtySize) -> io::Result<()> {
        if self.exit.is_some() {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the terminal has ended",
            ));
        }
        let size = winsize(size)?;
        // SAFETY: the master is open for as long as `self`; TIOCSWINSZ reads a winsize, which
        // lives for the call.
        if unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &size) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    /// Sends `SIGHUP` as the kernel does when a terminal goes away: to the program's process
    /// group and to the terminal's foreground group, which differs when a shell with job
    /// control runs a command. An empty group, or a program already reaped, is no error.
    pub(crate) fn hangup(&self) -> io::Result<()> {
        if self.exit.is_some() {
            return Ok(());
        }
        let Some(pid) = self.child.id() else {
            return Ok(());
        };
        let group = libc::pid_t::try_from(pid).map_err(io::Error::other)?;
        // SAFETY: the master is open for as long as `self`; the call takes no pointer.
        let foreground = unsafe { libc::tcgetpgrp(self.master.as_raw_fd()) };
        let mut groups = vec![group];
        if foreground > 0 && foreground != group {
            groups.push(foreground);
        }
        for group in groups {
            // SAFETY: `kill` takes no pointer; a negative pid names a process group.
            if unsafe { libc::kill(-group, libc::SIGHUP) } < 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(libc::ESRCH) {
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.exit.is_none() {
            self.exit = self.child.try_wait()?;
        }
        Ok(self.exit)
    }

    /// Cancel-safe: the group's wait keeps the status once the program has been reaped.
    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        let status = self.child.wait().await?;
        self.exit = Some(status);
        Ok(status)
    }

    /// Kills the group, then waits for the program. A group already empty is no error.
    pub(crate) async fn kill(&mut self) -> io::Result<()> {
        if let Err(e) = self.child.start_kill()
            && e.raw_os_error() != Some(libc::ESRCH)
        {
            return Err(e);
        }
        self.wait().await.map(drop)
    }
}

impl Drop for RawPty {
    /// Kills the group, as the Job object's close does on Windows: what the program started
    /// in its group dies even when the program itself has exited. The group id is the
    /// program's pid, which the system gives to no other process while the group has members;
    /// once the group is empty and the program reaped, the signal finds no one (or, after the
    /// system has cycled through every pid, a new group of that id: the same window
    /// `process-wrap` leaves on a kill after exit).
    fn drop(&mut self) {
        let _ = self.child.start_kill();
    }
}

/// The terminal's size. Each side is 1 to 32767, the range of the Windows console, so a size
/// valid on one platform is valid on the other.
fn winsize(size: PtySize) -> io::Result<libc::winsize> {
    let fits = |n: u16| (1..=i16::MAX as u16).contains(&n);
    if fits(size.cols) && fits(size.rows) {
        Ok(libc::winsize {
            ws_row: size.rows,
            ws_col: size.cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        })
    } else {
        Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "a terminal of {}x{} cells: each side must be 1 to {}",
                size.cols,
                size.rows,
                i16::MAX
            ),
        ))
    }
}
