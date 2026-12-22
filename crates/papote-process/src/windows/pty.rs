//! A program on a pseudoconsole (ConPTY), by the Win32 calls themselves.
//!
//! The child starts suspended, joins a new kill-on-close Job object, then runs, as the piped
//! children of [`super::spawn`] do: nothing it starts can escape the job before it is in it.
//!
//! The pseudoconsole's host (`conhost.exe`, or `OpenConsole.exe` when one is shipped beside
//! the program) is started by `CreatePseudoConsole` as a child of **this** process, not of the
//! shell: it is not in the job. It ends when the pseudoconsole is closed, which a thread of
//! this module does once the child has exited, and when this process dies, by the kill-on-close
//! job [`super::pty_host`] puts it in (both proved by `pty_tests`).

use super::{AttributeList, new_job, pipe_for, raw, spawn_lock, wide};
use crate::Spec;
use crate::pty::PtySize;
use crate::spec::Flow;
use std::fs::File;
use std::io;
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::process::ExitStatus;
use std::sync::{Arc, Mutex};
use tokio::sync::watch;
use windows::Win32::Foundation::{HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
use windows::Win32::System::Console::{
    COORD, ClosePseudoConsole, CreatePseudoConsole, HPCON, ResizePseudoConsole,
    SetConsoleCtrlHandler,
};
use windows::Win32::System::JobObjects::{AssignProcessToJobObject, TerminateJobObject};
use windows::Win32::System::Threading::{
    CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW, EXTENDED_STARTUPINFO_PRESENT,
    GetExitCodeProcess, INFINITE, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE, PROCESS_INFORMATION,
    ResumeThread, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

/// The child's exit, once seen: its status, or the OS error the wait for it met.
type Exit = Option<Result<ExitStatus, i32>>;

/// A child on a pseudoconsole: its Job object (whose only strong handle this is, so dropping
/// it kills the tree), the console, and this process's ends of the console's two pipes.
#[derive(Debug)]
pub(crate) struct RawPty {
    /// Shared only with [`super::pty_front::Probe`]s, which hold it weakly: the last strong
    /// handle is this one, so dropping `self` still closes the job and kills the tree.
    job: Arc<OwnedHandle>,
    pid: u32,
    console: Arc<Console>,
    exit: watch::Receiver<Exit>,
    input: Option<File>,
    output: Option<File>,
}

/// The pseudoconsole, until it is closed. Closing it ends its host and gives the reader of its
/// output the end of file.
#[derive(Debug)]
struct Console(Mutex<Option<HPCON>>);

impl Console {
    fn resize(&self, size: COORD) -> io::Result<()> {
        let open = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let Some(console) = *open else {
            return Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "the terminal has ended",
            ));
        };
        // SAFETY: the console is open while the lock is held: `close` takes it under the lock.
        Ok(unsafe { ResizePseudoConsole(console, size) }?)
    }

    /// Closes it, once. Before Windows 11 24H2 the call waits until the host has written its
    /// last frame, so it runs on the watching thread, never on the runtime.
    fn close(&self) {
        let taken = self.0.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some(console) = taken {
            // SAFETY: the console was created by `spawn` and is closed here only, once.
            unsafe { ClosePseudoConsole(console) };
        }
    }
}

impl Drop for Console {
    fn drop(&mut self) {
        self.close();
    }
}

/// Starts `spec`'s program on a new pseudoconsole of `size`.
pub(crate) fn spawn(spec: &Spec, size: PtySize) -> io::Result<RawPty> {
    let size = coord(size)?;
    let input = pipe_for(Flow::ToChild)?;
    let output = pipe_for(Flow::FromChild)?;
    let (Some(ours_in), Some(ours_out)) = (input.ours, output.ours) else {
        return Err(io::Error::other("a pipe without this process's end"));
    };
    let console = {
        // `CreatePseudoConsole` starts the host with its two pipe ends inheritable: no other
        // spawn of this crate may run meanwhile, or its child would hold them too and the
        // output would never end.
        // Held until the host is in the hosts' job, which is how `adopt_new_host` tells it.
        let _lock = spawn_lock();
        let hosts = super::pty_host::hosts_now()?;
        // SAFETY: both handles are open pipe ends; the host takes its own copies of them.
        let console = unsafe {
            CreatePseudoConsole(
                size,
                HANDLE(raw(&input.theirs)),
                HANDLE(raw(&output.theirs)),
                0,
            )
        }?;
        // Owned from here: an error below closes it, and with it the host.
        let console = Console(Mutex::new(Some(console)));
        super::pty_host::adopt_new_host(&hosts)?;
        console
    };
    let console = Arc::new(console);
    // The host holds its copies: ours close here, so the output ends once the host does.
    drop((input.theirs, output.theirs));
    let (process, job, pid) = start(spec, &console)?;
    let (tell, exit) = watch::channel(None);
    let watched = Arc::clone(&console);
    std::thread::Builder::new()
        .name(format!("papote-pty-{pid}"))
        .spawn(move || watch_exit(&process, &tell, &watched))?;
    Ok(RawPty {
        job: Arc::new(job),
        pid,
        console,
        exit,
        input: Some(File::from(ours_in)),
        output: Some(File::from(ours_out)),
    })
}

/// Creates the child on `console`, suspended, puts it in a new job and runs it. Returns its
/// process handle, the job and its id. A failure closes the console (its `Arc` is dropped by
/// the caller with nothing else holding it).
fn start(spec: &Spec, console: &Console) -> io::Result<(OwnedHandle, OwnedHandle, u32)> {
    let mut line =
        super::block::command_line(spec.program.as_os_str(), &spec.args, &spec.quoted_args)?;
    let env = if spec.clear_env || !spec.env.is_empty() {
        let base: Vec<_> = if spec.clear_env {
            crate::spec::cleared_base()
        } else {
            std::env::vars_os().collect()
        };
        Some(super::block::environment_block(base, &spec.env)?)
    } else {
        None
    };
    let cwd: Option<Vec<u16>> = spec.cwd.as_ref().map(|dir| wide(dir.as_os_str()));
    let job = new_job(None)?;
    let handle = console
        .0
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .ok_or_else(|| io::Error::other("the console closed before its program started"))?;
    // SAFETY: the attribute's value is the console handle itself (not a pointer to it), as
    // `PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE` asks; nothing is read through it after the call.
    let attributes = unsafe {
        AttributeList::new(
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            handle.0 as *const std::ffi::c_void,
            size_of::<HPCON>(),
        )
    }?;
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    // Without this a child whose parent's standard handles are redirected (the server's are
    // pipes) writes to those instead of the console; invalid handles send it to the console.
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
    startup.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
    startup.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
    startup.lpAttributeList = attributes.list;
    // No `CREATE_NO_WINDOW`: the pseudoconsole is the child's console, and it has no window.
    let mut flags = CREATE_SUSPENDED | EXTENDED_STARTUPINFO_PRESENT;
    if env.is_some() {
        flags |= CREATE_UNICODE_ENVIRONMENT;
    }
    let mut info = PROCESS_INFORMATION::default();
    process_ctrl_c()?;
    // SAFETY: every pointer handed in lives until the call returns; the command line buffer is
    // writable, as the call asks. Nothing is inherited: the console reaches the child through
    // the attribute, not through handles.
    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            false,
            flags,
            env.as_ref().map(|e| e.as_ptr().cast()),
            cwd.as_ref().map_or(PCWSTR::null(), |c| PCWSTR(c.as_ptr())),
            &startup.StartupInfo,
            &mut info,
        )
    }?;
    drop(attributes);
    // SAFETY: CreateProcessW succeeded: both handles are new and owned by nobody else.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(info.hProcess.0),
            OwnedHandle::from_raw_handle(info.hThread.0),
        )
    };
    // SAFETY: both handles are open; the process is suspended, so it has started nothing yet.
    let joined = unsafe { AssignProcessToJobObject(HANDLE(raw(&job)), HANDLE(raw(&process))) };
    // SAFETY: the thread handle is open; resuming runs the child, now inside the job.
    if joined.is_err() || unsafe { ResumeThread(HANDLE(raw(&thread))) } == u32::MAX {
        let error = io::Error::last_os_error();
        // SAFETY: the process handle is open; ending a child that never ran.
        let _ = unsafe { TerminateProcess(HANDLE(raw(&process)), 1) };
        return Err(error);
    }
    Ok((process, job, info.dwProcessId))
}

/// Has this process handle Ctrl C again, so the terminal's program does too.
///
/// A process started in a new process group (`CREATE_NEW_PROCESS_GROUP`: Node's `detached`,
/// `start /b`, some launchers up the chain) starts **ignoring Ctrl C**, and `CreateProcessW`
/// copies that state into every child, a console's program included: the console's
/// `CTRL_C_EVENT` for byte 0x03 then reached nothing (*verified* 2026-12-04: `ping` under the
/// server ran on; with the state cleared it ended in 4 ms). Windows has no call that reads the
/// state, so it cannot be put back after the spawn: it stays cleared. This process then gets
/// Ctrl C from a console it is attached to, as any console program does; the server listens
/// for it as a stop (`os_signals.rs`), which the inherited state had silenced.
fn process_ctrl_c() -> io::Result<()> {
    // SAFETY: no handler routine is given; `false` only clears the process's ignore state.
    Ok(unsafe { SetConsoleCtrlHandler(None, false) }?)
}

/// Runs on a thread of its own: waits for the child, says how it ended, then closes the
/// console so the reader of its output reaches the end of file.
fn watch_exit(process: &OwnedHandle, tell: &watch::Sender<Exit>, console: &Console) {
    let handle = HANDLE(raw(process));
    // SAFETY: the process handle is open for as long as this thread, which owns it.
    let exit = if unsafe { WaitForSingleObject(handle, INFINITE) } == WAIT_OBJECT_0 {
        let mut code = 0u32;
        // SAFETY: as above; `code` is a valid place to write.
        match unsafe { GetExitCodeProcess(handle, &mut code) } {
            Ok(()) => Ok(ExitStatus::from_raw(code)),
            Err(e) => Err(e.code().0),
        }
    } else {
        Err(io::Error::last_os_error().raw_os_error().unwrap_or(-1))
    };
    tell.send_replace(Some(exit));
    console.close();
}

impl RawPty {
    pub(crate) fn id(&self) -> Option<u32> {
        self.exit.borrow().is_none().then_some(self.pid)
    }

    pub(crate) fn output_mut(&mut self) -> &mut Option<File> {
        &mut self.output
    }

    pub(crate) fn input_mut(&mut self) -> &mut Option<File> {
        &mut self.input
    }

    pub(crate) fn resize(&self, size: PtySize) -> io::Result<()> {
        self.console.resize(coord(size)?)
    }

    /// Closes the pseudoconsole on a thread of its own: before Windows 11 24H2 the call waits
    /// for the host to end, which waits for its programs to leave.
    pub(crate) fn hangup(&self) -> io::Result<()> {
        let console = Arc::clone(&self.console);
        std::thread::Builder::new()
            .name(format!("papote-pty-hangup-{}", self.pid))
            .spawn(move || console.close())
            .map(drop)
    }

    pub(crate) fn try_wait(&self) -> io::Result<Option<ExitStatus>> {
        (*self.exit.borrow()).map(ended).transpose()
    }

    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        let exit =
            self.exit.wait_for(Option::is_some).await.map_err(|_| {
                io::Error::other("the thread watching the terminal's program ended")
            })?;
        match *exit {
            Some(e) => ended(e),
            None => Err(io::Error::other("no exit")),
        }
    }

    /// Ends every process of the job, then waits for the direct child.
    pub(crate) async fn kill(&mut self) -> io::Result<()> {
        // SAFETY: the job handle is open for as long as `self`.
        unsafe { TerminateJobObject(HANDLE(raw(&self.job)), 1) }?;
        self.wait().await.map(drop)
    }

    /// What looks into the job without keeping it open.
    pub(crate) fn probe(&self) -> super::pty_front::Probe {
        super::pty_front::Probe::new(Arc::downgrade(&self.job), self.pid)
    }

    /// The Job object, for the tests proving who is in it.
    #[cfg(test)]
    pub(crate) fn job(&self) -> &OwnedHandle {
        &self.job
    }
}

fn ended(exit: Result<ExitStatus, i32>) -> io::Result<ExitStatus> {
    exit.map_err(io::Error::from_raw_os_error)
}

/// The console's size, which counts in `i16`.
fn coord(size: PtySize) -> io::Result<COORD> {
    let fits = |n: u16| i16::try_from(n).ok().filter(|n| *n > 0);
    match (fits(size.cols), fits(size.rows)) {
        (Some(x), Some(y)) => Ok(COORD { X: x, Y: y }),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!(
                "a terminal of {}x{} cells: each side must be 1 to {}",
                size.cols,
                size.rows,
                i16::MAX
            ),
        )),
    }
}

#[cfg(test)]
#[path = "pty_tests.rs"]
mod tests;
