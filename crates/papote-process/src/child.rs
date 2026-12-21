//! Starting a process under supervision and holding it.

use crate::{ChildStderr, ChildStdin, ChildStdout, MemoryMeter, ProcessError, Spec, pipes};
use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use std::process::ExitStatus;

/// A running process and the tree under it. Dropping it kills the tree; so does the death of
/// this process on Windows (the Job object's only handle is ours, created kill-on-close).
/// On Unix a crash of this process leaves the group running: a child that must not outlive
/// us also watches its stdin (as `papote-server --exit-on-stdin-close` does).
#[derive(Debug)]
pub struct Supervised {
    child: Child,
    program: String,
    pipes: Vec<(u32, tokio::fs::File)>,
    /// Unix: the whole group is known to be reaped (a group's `wait` or `kill` ended), so its
    /// id may name another group by now and must not be signalled.
    #[cfg(unix)]
    group_reaped: bool,
}

/// The child itself: started by `process-wrap`, or on Windows by this crate when it has extra
/// pipes (the standard library cannot hand them over there) or a memory limit (`process-wrap`
/// keeps its Job object to itself, so no limit can be set on it).
#[derive(Debug)]
enum Child {
    Wrapped(Box<dyn ChildWrapper>),
    #[cfg(windows)]
    Raw(crate::windows::RawChild),
}

/// Starts `spec` in its own Job object (Windows) or process group (Unix), with no console
/// window on Windows. The pipes asked for in the spec are taken with [`Supervised::take_stdin`]
/// and its siblings, and [`Supervised::take_pipe`] for the extra ones.
pub fn spawn(spec: &Spec) -> Result<Supervised, ProcessError> {
    let program = spec.program.display().to_string();
    let failed = |source| ProcessError::Spawn {
        program: program.clone(),
        source,
    };
    pipes::check(&spec.pipes).map_err(failed)?;
    #[cfg(windows)]
    let batch = crate::windows::launcher::with_batch_env(spec);
    #[cfg(windows)]
    let spec = batch.as_ref().unwrap_or(spec);
    #[cfg(windows)]
    if spec.plain_batch_args {
        crate::windows::launcher::check(&spec.program, &spec.args)?;
    }
    #[cfg(windows)]
    if !spec.pipes.is_empty() || spec.memory_limit.is_some() {
        let (child, ours) = crate::windows::spawn(spec).map_err(failed)?;
        return Ok(Supervised {
            child: Child::Raw(child),
            program,
            pipes: ours
                .into_iter()
                .map(|(fd, f)| (fd, pipes::into_async(f)))
                .collect(),
            #[cfg(unix)]
            group_reaped: false,
        });
    }
    // Unix: held from the creation of the extra pipes (not yet close-on-exec on macOS) to the
    // end of the spawn, so no other spawn of this crate forks while they are inheritable.
    #[cfg(unix)]
    let _lock = crate::unix::spawn_lock();
    #[cfg(unix)]
    let prepared = pipes::unix::Prepared::new(&spec.pipes).map_err(failed)?;
    let mut command = CommandWrap::with_new(&spec.program, |c| {
        configure(c, spec);
        c.stdin(spec.stdin.stdio())
            .stdout(spec.stdout.stdio())
            .stderr(spec.stderr.stdio());
        #[cfg(unix)]
        #[allow(
            unsafe_code,
            reason = "pre_exec is unsafe; the SAFETY comment says why it holds"
        )]
        if !spec.pipes.is_empty() {
            // SAFETY: the installer only calls dup2 on descriptors it was given, which is
            // async-signal-safe, and allocates nothing.
            unsafe {
                c.pre_exec(prepared.installer());
            }
        }
    });
    command.wrap(KillOnDrop);
    #[cfg(windows)]
    {
        use process_wrap::tokio::{CreationFlags, JobObject};
        use windows::Win32::System::Threading::CREATE_NO_WINDOW;
        command
            .wrap(CreationFlags(CREATE_NO_WINDOW))
            .wrap(JobObject);
    }
    #[cfg(unix)]
    {
        use process_wrap::tokio::ProcessGroup;
        command.wrap(ProcessGroup::leader());
    }
    let child = {
        // Not while another spawn of this crate holds handles inheritable for its child (on
        // Unix the lock is taken above, around the pipes' creation too).
        #[cfg(windows)]
        let _lock = crate::windows::spawn_lock();
        command.spawn().map_err(failed)?
    };
    #[cfg(unix)]
    let ours = prepared.ours;
    #[cfg(not(unix))]
    let ours: Vec<(u32, std::fs::File)> = Vec::new();
    Ok(Supervised {
        child: Child::Wrapped(child),
        program,
        pipes: ours
            .into_iter()
            .map(|(fd, f)| (fd, pipes::into_async(f)))
            .collect(),
        #[cfg(unix)]
        group_reaped: false,
    })
}

/// Gives `command` the spec's arguments, environment and folder: what every spawn of the crate
/// shares, whatever its streams are.
pub(crate) fn configure(command: &mut tokio::process::Command, spec: &Spec) {
    for (index, arg) in spec.args.iter().enumerate() {
        #[cfg(windows)]
        if spec.quoted_args.contains(&index) {
            command.raw_arg(crate::windows::quoted_arg(arg));
            continue;
        }
        #[cfg(not(windows))]
        let _ = index;
        command.arg(arg);
    }
    if spec.clear_env {
        command.env_clear();
        command.envs(crate::spec::cleared_base());
    }
    for (key, value) in &spec.env {
        match value {
            Some(v) => {
                command.env(key, v);
            }
            None => {
                command.env_remove(key);
            }
        }
    }
    if let Some(dir) = &spec.cwd {
        command.current_dir(dir);
    }
}

impl Supervised {
    /// The OS process id, while it runs.
    pub fn id(&self) -> Option<u32> {
        match &self.child {
            Child::Wrapped(c) => c.id(),
            #[cfg(windows)]
            Child::Raw(c) => c.id(),
        }
    }

    /// A reader of the memory its tree holds, for a task that polls it while this is held
    /// elsewhere ([`MemoryMeter`]). Made once the child has ended, it reads nothing.
    pub fn memory_meter(&self) -> MemoryMeter {
        match &self.child {
            Child::Wrapped(c) => MemoryMeter::rooted_at(c.id()),
            #[cfg(windows)]
            Child::Raw(c) => MemoryMeter::job(&c.job),
        }
    }

    /// The bytes its tree holds now, as [`MemoryMeter::used`] reads them. Blocks for the few
    /// milliseconds the reading takes.
    pub fn memory_used(&self) -> Result<u64, ProcessError> {
        self.memory_meter().used()
    }

    /// The program it runs, for messages.
    pub fn program(&self) -> &str {
        &self.program
    }

    /// Takes the stdin pipe (once). Dropping it closes the child's standard input.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        match &mut self.child {
            Child::Wrapped(c) => c.stdin().take(),
            #[cfg(windows)]
            Child::Raw(c) => c.stdin.take(),
        }
    }

    /// Takes the stdout pipe (once). Read it to the end, or the child blocks once the pipe
    /// buffer is full.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        match &mut self.child {
            Child::Wrapped(c) => c.stdout().take(),
            #[cfg(windows)]
            Child::Raw(c) => c.stdout.take(),
        }
    }

    /// Takes the stderr pipe (once); same caution as [`Supervised::take_stdout`].
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        match &mut self.child {
            Child::Wrapped(c) => c.stderr().take(),
            #[cfg(windows)]
            Child::Raw(c) => c.stderr.take(),
        }
    }

    /// Takes this process's end of the extra pipe given as descriptor `fd` ([`Spec::pipe`]),
    /// once: written when the child reads it, read when the child writes it. Reads and writes
    /// run on the runtime's blocking pool. Dropping it closes this end: the child sees the end
    /// of its input, or a broken pipe.
    pub fn take_pipe(&mut self, fd: u32) -> Option<tokio::fs::File> {
        let at = self.pipes.iter().position(|(f, _)| *f == fd)?;
        Some(self.pipes.swap_remove(at).1)
    }

    /// Waits for the process to exit. Cancel-safe: dropping the future leaves it running.
    pub async fn wait(&mut self) -> Result<ExitStatus, ProcessError> {
        let status = match &mut self.child {
            Child::Wrapped(c) => c.wait().await?,
            #[cfg(windows)]
            Child::Raw(c) => c.wait().await?,
        };
        // A group's wait returns once every process of the group is reaped.
        #[cfg(unix)]
        {
            self.group_reaped = true;
        }
        Ok(status)
    }

    /// Whether it has exited, without waiting.
    pub fn try_wait(&mut self) -> Result<Option<ExitStatus>, ProcessError> {
        Ok(match &mut self.child {
            Child::Wrapped(c) => c.try_wait()?,
            #[cfg(windows)]
            Child::Raw(c) => c.try_wait()?,
        })
    }

    /// Kills the whole tree and waits for the direct child to be gone.
    pub async fn kill(&mut self) -> Result<(), ProcessError> {
        match &mut self.child {
            Child::Wrapped(c) => Box::into_pin(c.kill()).await?,
            #[cfg(windows)]
            Child::Raw(c) => c.kill().await?,
        }
        #[cfg(unix)]
        {
            self.group_reaped = true;
        }
        Ok(())
    }

    /// Stops the tree, giving the child `grace` to end on its own first: on Unix its group is
    /// sent `SIGTERM`, then killed if the child still runs after `grace`; on Windows it is
    /// killed at once, as [`Supervised::kill`] does, the Job object reaching every process
    /// under it.
    ///
    /// For a child that starts processes leading groups of their own (the plugin runner's
    /// programs): a kill of its group does not reach them, so it is given the chance to end
    /// them itself.
    pub async fn stop(&mut self, grace: std::time::Duration) -> Result<(), ProcessError> {
        #[cfg(unix)]
        {
            let Child::Wrapped(child) = &mut self.child;
            if matches!(child.try_wait(), Ok(None))
                && child.signal(libc::SIGTERM).is_ok()
                && let Ok(Ok(_)) = tokio::time::timeout(grace, child.wait()).await
            {
                // The wait of a group returns once every process of the group is reaped:
                // nothing is left to kill.
                self.group_reaped = true;
                return Ok(());
            }
        }
        #[cfg(not(unix))]
        let _ = grace;
        self.kill().await
    }
}

/// On Unix, tokio's kill-on-drop ([`KillOnDrop`]) kills the group's leader only: what it
/// started (a shell's program, claude's tools) would live on, holding the pipes. The whole
/// group is killed here, even once its first process has exited (a group's `try_wait` answers
/// from the leader's exit, with the rest of the group possibly running), unless a `wait`,
/// `stop` or `kill` saw every process of the group reaped (its id may name another group by
/// then). `ESRCH`, for a group already gone, is ignored. On Windows the Job object, closed
/// with the child, ends the tree.
#[cfg(unix)]
impl Drop for Supervised {
    fn drop(&mut self) {
        let Child::Wrapped(child) = &mut self.child;
        if !self.group_reaped {
            let _ = child.start_kill();
        }
    }
}
