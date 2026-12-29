//! Starting a child with extra pipes on Windows, by `CreateProcessW` itself; and one with a
//! memory limit, which needs a Job object of ours (`process-wrap` keeps its own to itself).
//!
//! The standard library cannot: a child built on the MSVC C runtime (Chromium is) finds its
//! descriptors 3 and up only in `STARTUPINFO.lpReserved2`, a table the runtime of the parent
//! fills when it spawns ([`block::crt_table`], the layout libuv writes for Node, whose
//! `child_process` stdio entries Puppeteer uses to give Chromium its pipe). So this module does
//! what `process-wrap` does for the others, by hand: the child starts suspended, joins a new Job
//! object created kill-on-close, then runs; no console window.
//!
//! Only the listed handles reach the child (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`), and they are
//! made inheritable only while [`spawn_lock`] is held, which every spawn of this crate takes, so
//! no other child of this process picks them up.

mod block;
pub(crate) use block::quoted_arg;
pub(crate) mod launcher;
pub(crate) mod memory;
pub(crate) mod pty;
pub(crate) mod pty_front;
mod pty_host;

use crate::spec::Flow;
use crate::{ChildStderr, ChildStdin, ChildStdout, Io, Spec};
use std::fs::File;
use std::io;
use std::os::windows::io::{AsHandle, AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::process::ExitStatus;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use windows::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, SetHandleInformation, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_JOB_MEMORY,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectExtendedLimitInformation, SetInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::{
    CREATE_NO_WINDOW, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT, CreateProcessW,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetExitCodeProcess,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROCESS_INFORMATION, ResumeThread, STARTF_USESTDHANDLES,
    STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR};

/// How often [`RawChild::wait`] looks whether the child has ended. Polling keeps the wait
/// cancel-safe without a thread parked per child.
const POLL: Duration = Duration::from_millis(50);

static SPAWN: Mutex<()> = Mutex::new(());

/// Held around every spawn of this crate: while it is, the handles one child is to inherit are
/// inheritable, and a concurrent spawn (whose `CreateProcessW` inherits every inheritable
/// handle) must not run.
pub(crate) fn spawn_lock() -> MutexGuard<'static, ()> {
    SPAWN.lock().unwrap_or_else(|p| p.into_inner())
}

/// [`spawn_lock`] when no spawn holds it now, for [`crate::exit`].
pub(crate) fn try_spawn_lock() -> Option<MutexGuard<'static, ()>> {
    match SPAWN.try_lock() {
        Ok(guard) => Some(guard),
        Err(std::sync::TryLockError::Poisoned(p)) => Some(p.into_inner()),
        Err(std::sync::TryLockError::WouldBlock) => None,
    }
}

/// A child this module started: its process, its Job object (whose only strong handle this is,
/// so dropping it kills the tree; a [`crate::MemoryMeter`] holds it weakly) and this process's
/// ends of its standard pipes.
#[derive(Debug)]
pub(crate) struct RawChild {
    process: OwnedHandle,
    pub(crate) job: Arc<OwnedHandle>,
    pid: u32,
    status: Option<ExitStatus>,
    pub(crate) stdin: Option<ChildStdin>,
    pub(crate) stdout: Option<ChildStdout>,
    pub(crate) stderr: Option<ChildStderr>,
}

/// What the child is given for one descriptor, and this process's end when it is a pipe.
struct Given {
    theirs: OwnedHandle,
    ours: Option<OwnedHandle>,
}

/// Starts `spec`, whose extra pipes were checked. Returns the child and this process's end of
/// each extra pipe, by descriptor.
pub(crate) fn spawn(spec: &Spec) -> io::Result<(RawChild, Vec<(u32, File)>)> {
    // Taken first, so it is released last: every handle made inheritable below is closed, on
    // every path, before another spawn can run.
    let _lock = spawn_lock();
    let stdin = standard(spec.stdin, Flow::ToChild, Stdio::In)?;
    let stdout = standard(spec.stdout, Flow::FromChild, Stdio::Out)?;
    let stderr = standard(spec.stderr, Flow::FromChild, Stdio::Err)?;
    let mut extra = Vec::new();
    for (fd, flow) in &spec.pipes {
        extra.push((*fd, pipe_for(*flow)?));
    }
    let max_fd = extra.iter().map(|(fd, _)| *fd).max().unwrap_or(2) as usize;
    // Descriptors 0 to 2 are left to the runtime, which takes them from the standard handles
    // below; the extra ones are open pipes.
    let mut entries = vec![(0u8, -1isize); max_fd + 1];
    for (fd, given) in &extra {
        entries[*fd as usize] = (block::FOPEN | block::FPIPE, raw(&given.theirs) as isize);
    }
    let mut table = block::crt_table(&entries);
    let mut line = block::command_line(spec.program.as_os_str(), &spec.args, &spec.quoted_args)?;
    let env = if spec.clear_env || !spec.env.is_empty() {
        let base: Vec<_> = if spec.clear_env {
            crate::spec::cleared_base()
        } else {
            std::env::vars_os().collect()
        };
        Some(block::environment_block(base, &spec.env)?)
    } else {
        None
    };
    let cwd: Option<Vec<u16>> = spec.cwd.as_ref().map(|dir| wide(dir.as_os_str()));
    let job = new_job(spec.memory_limit)?;

    let inherited: Vec<HANDLE> = [&stdin, &stdout, &stderr]
        .into_iter()
        .chain(extra.iter().map(|(_, g)| g))
        .map(|g| HANDLE(raw(&g.theirs)))
        .collect();
    // SAFETY: `inherited` outlives the spawn below, which is the only use of the list.
    let attributes = unsafe {
        AttributeList::new(
            PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
            inherited.as_ptr().cast(),
            std::mem::size_of_val(inherited.as_slice()),
        )
    }?;
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    startup.StartupInfo.hStdInput = HANDLE(raw(&stdin.theirs));
    startup.StartupInfo.hStdOutput = HANDLE(raw(&stdout.theirs));
    startup.StartupInfo.hStdError = HANDLE(raw(&stderr.theirs));
    // No extra pipe (a spec here for its memory limit): no table, as the standard library
    // starts a child, which then finds its three streams in the standard handles alone.
    if !extra.is_empty() {
        startup.StartupInfo.cbReserved2 = u16::try_from(table.len())
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "too many descriptors"))?;
        startup.StartupInfo.lpReserved2 = table.as_mut_ptr();
    }
    startup.lpAttributeList = attributes.list;
    let mut flags = CREATE_SUSPENDED | CREATE_NO_WINDOW | EXTENDED_STARTUPINFO_PRESENT;
    if env.is_some() {
        flags |= CREATE_UNICODE_ENVIRONMENT;
    }
    let mut info = PROCESS_INFORMATION::default();
    for handle in &inherited {
        // SAFETY: each handle is one of ours, open until the end of this function.
        unsafe { SetHandleInformation(*handle, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }?;
    }
    // SAFETY: every pointer handed in (command line, environment, folder, startup information,
    // its descriptor table and attribute list) lives until the call returns; the command line
    // buffer is writable, as the call asks.
    unsafe {
        CreateProcessW(
            PCWSTR::null(),
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            flags,
            env.as_ref().map(|e| e.as_ptr().cast()),
            cwd.as_ref().map_or(PCWSTR::null(), |c| PCWSTR(c.as_ptr())),
            &startup.StartupInfo,
            &mut info,
        )
    }?;
    drop(attributes);
    // SAFETY: CreateProcessW succeeded, and `info` is its answer.
    let process = unsafe { run_in_job(&info, &job) }?;
    let child = RawChild {
        process,
        job: Arc::new(job),
        pid: info.dwProcessId,
        status: None,
        stdin: stdin.ours.map(ChildStdin::from_std_handle).transpose()?,
        stdout: stdout.ours.map(ChildStdout::from_std_handle).transpose()?,
        stderr: stderr.ours.map(ChildStderr::from_std_handle).transpose()?,
    };
    // The child's copies stay open in the child; ours (`theirs` here) close with the `Given`s,
    // before the lock is released.
    let pipes = extra
        .into_iter()
        .filter_map(|(fd, given)| given.ours.map(|ours| (fd, File::from(ours))))
        .collect();
    Ok((child, pipes))
}

/// Takes the suspended child `info` describes into `job`, then lets it run, so nothing it starts
/// can escape the job. When that fails the child is ended, never run. Returns its process
/// handle, which this then owns; the thread handle is closed.
///
/// # Safety
///
/// `info` is what a successful `CreateProcessW` (with `CREATE_SUSPENDED`) answered, its two
/// handles new and owned by nobody else.
unsafe fn run_in_job(info: &PROCESS_INFORMATION, job: &OwnedHandle) -> io::Result<OwnedHandle> {
    // SAFETY: the caller's: both handles are new and owned by nobody else.
    let (process, thread) = unsafe {
        (
            OwnedHandle::from_raw_handle(info.hProcess.0),
            OwnedHandle::from_raw_handle(info.hThread.0),
        )
    };
    // SAFETY: both handles are open; the process is suspended, so it has started nothing yet.
    let joined = unsafe { AssignProcessToJobObject(HANDLE(raw(job)), HANDLE(raw(&process))) };
    // SAFETY: the thread handle is open; resuming runs the child, now inside the job.
    if joined.is_err() || unsafe { ResumeThread(HANDLE(raw(&thread))) } == u32::MAX {
        let error = io::Error::last_os_error();
        // SAFETY: the process handle is open; ending a child that never ran.
        let _ = unsafe { TerminateProcess(HANDLE(raw(&process)), 1) };
        return Err(error);
    }
    Ok(process)
}

impl RawChild {
    pub(crate) fn id(&self) -> Option<u32> {
        self.status.is_none().then_some(self.pid)
    }

    pub(crate) fn try_wait(&mut self) -> io::Result<Option<ExitStatus>> {
        if self.status.is_some() {
            return Ok(self.status);
        }
        let handle = HANDLE(raw(&self.process));
        // SAFETY: the process handle is open for as long as `self`.
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_OBJECT_0 => {
                let mut code = 0u32;
                // SAFETY: as above; `code` is a valid place to write.
                unsafe { GetExitCodeProcess(handle, &mut code) }?;
                self.status = Some(ExitStatus::from_raw(code));
                Ok(self.status)
            }
            WAIT_TIMEOUT => Ok(None),
            _ => Err(io::Error::last_os_error()),
        }
    }

    pub(crate) async fn wait(&mut self) -> io::Result<ExitStatus> {
        loop {
            if let Some(status) = self.try_wait()? {
                return Ok(status);
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// Ends every process of the job, then waits for the direct child.
    pub(crate) async fn kill(&mut self) -> io::Result<()> {
        // SAFETY: the job handle is open for as long as `self`.
        unsafe { TerminateJobObject(HANDLE(raw(&self.job)), 1) }?;
        self.wait().await.map(drop)
    }
}

/// Which standard stream, to inherit this process's own.
#[derive(Clone, Copy)]
enum Stdio {
    In,
    Out,
    Err,
}

/// What the child gets as one standard stream.
fn standard(io: Io, flow: Flow, which: Stdio) -> io::Result<Given> {
    match io {
        Io::Piped => pipe_for(flow),
        Io::Null => null_device(),
        Io::Inherit => {
            let own = match which {
                Stdio::In => std::io::stdin().as_handle().try_clone_to_owned(),
                Stdio::Out => std::io::stdout().as_handle().try_clone_to_owned(),
                Stdio::Err => std::io::stderr().as_handle().try_clone_to_owned(),
            };
            // A GUI process may have no standard streams: the child gets `NUL` instead.
            match own {
                Ok(theirs) => Ok(Given { theirs, ours: None }),
                Err(_) => null_device(),
            }
        }
    }
}

fn null_device() -> io::Result<Given> {
    Ok(Given {
        theirs: null_handle()?,
        ours: None,
    })
}

fn null_handle() -> io::Result<OwnedHandle> {
    let nul = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .open("NUL")?;
    Ok(nul.into())
}

/// A synchronous anonymous pipe, the child's end flowing as `flow` says. Neither end is
/// inheritable yet.
fn pipe_for(flow: Flow) -> io::Result<Given> {
    let (mut read, mut write) = (HANDLE::default(), HANDLE::default());
    // SAFETY: both out-pointers are valid; no security attributes, so neither end inherits.
    unsafe { CreatePipe(&mut read, &mut write, None, 0) }?;
    // SAFETY: CreatePipe succeeded: both handles are new and owned by nobody else.
    let (read, write) = unsafe {
        (
            OwnedHandle::from_raw_handle(read.0),
            OwnedHandle::from_raw_handle(write.0),
        )
    };
    Ok(match flow {
        Flow::ToChild => Given {
            theirs: read,
            ours: Some(write),
        },
        Flow::FromChild => Given {
            theirs: write,
            ours: Some(read),
        },
    })
}

/// A new Job object that kills its processes when its last handle closes and, given
/// `memory_limit`, refuses an allocation that would take its processes' commit charge past it.
fn new_job(memory_limit: Option<u64>) -> io::Result<OwnedHandle> {
    // SAFETY: no attributes and no name: an anonymous job.
    let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }?;
    // SAFETY: CreateJobObjectW succeeded: the handle is new and ours.
    let job = unsafe { OwnedHandle::from_raw_handle(job.0) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
    if let Some(bytes) = memory_limit {
        limits.BasicLimitInformation.LimitFlags |= JOB_OBJECT_LIMIT_JOB_MEMORY;
        // A limit past the address space is no limit: the most the field holds.
        limits.JobMemoryLimit = usize::try_from(bytes).unwrap_or(usize::MAX);
    }
    // SAFETY: the job handle is open; the pointer and size describe `limits`.
    unsafe {
        SetInformationJobObject(
            HANDLE(raw(&job)),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        )
    }?;
    Ok(job)
}

/// A process-thread attribute list holding one attribute: the only handles a child inherits,
/// or the pseudoconsole it is attached to. Deleted on drop.
struct AttributeList {
    list: LPPROC_THREAD_ATTRIBUTE_LIST,
    // Pointer-aligned storage the list lives in.
    _storage: Vec<usize>,
}

impl AttributeList {
    /// # Safety
    ///
    /// `value` and `value_size` must be what `attribute` asks for: for a handle list, a pointer
    /// to that many bytes, which outlive every spawn using the list, since the list points into
    /// them.
    unsafe fn new(
        attribute: usize,
        value: *const std::ffi::c_void,
        value_size: usize,
    ) -> io::Result<Self> {
        let mut size = 0usize;
        // SAFETY: a size query: no list is written. It fails with "insufficient buffer" and
        // sets `size`, which is all it is asked for.
        let _ = unsafe { InitializeProcThreadAttributeList(None, 1, None, &mut size) };
        let mut storage = vec![0usize; size.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(storage.as_mut_ptr().cast());
        // SAFETY: `storage` holds at least `size` bytes, pointer-aligned.
        unsafe { InitializeProcThreadAttributeList(Some(list), 1, None, &mut size) }?;
        let this = Self {
            list,
            _storage: storage,
        };
        // SAFETY: the list was initialised for one attribute; the caller vouches for `value`.
        unsafe {
            UpdateProcThreadAttribute(this.list, 0, attribute, Some(value), value_size, None, None)
        }?;
        Ok(this)
    }
}

impl Drop for AttributeList {
    fn drop(&mut self) {
        // SAFETY: the list was initialised in `new` and is deleted once.
        unsafe { DeleteProcThreadAttributeList(self.list) };
    }
}

fn raw(handle: &OwnedHandle) -> *mut std::ffi::c_void {
    handle.as_raw_handle()
}

fn wide(text: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    text.encode_wide().chain(std::iter::once(0)).collect()
}

/// This process's end of a standard pipe, as the runtime's child stream types.
trait FromStdHandle: Sized {
    fn from_std_handle(handle: OwnedHandle) -> io::Result<Self>;
}

// The standard library asks for an asynchronous handle when it reads one itself; here it never
// does: the runtime takes the raw handle back at once and reads it with blocking calls on its
// pool, which suit the synchronous pipe made above.
impl FromStdHandle for ChildStdin {
    fn from_std_handle(handle: OwnedHandle) -> io::Result<Self> {
        ChildStdin::from_std(std::process::ChildStdin::from(handle))
    }
}

impl FromStdHandle for ChildStdout {
    fn from_std_handle(handle: OwnedHandle) -> io::Result<Self> {
        ChildStdout::from_std(std::process::ChildStdout::from(handle))
    }
}

impl FromStdHandle for ChildStderr {
    fn from_std_handle(handle: OwnedHandle) -> io::Result<Self> {
        ChildStderr::from_std(std::process::ChildStderr::from(handle))
    }
}

/// Held by a test that counts the console hosts this process starts, and by every test that
/// starts terminals in parallel with it, so the count sees only its own.
#[cfg(test)]
pub(crate) static CONSOLE_HOSTS_COUNTED: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());
