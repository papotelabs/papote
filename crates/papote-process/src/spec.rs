//! What to start: program, arguments, environment, folder and the three streams.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

/// What one standard stream of the child is connected to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Io {
    /// Nothing: reads see end of file, writes are discarded.
    #[default]
    Null,
    /// A pipe this process reads or writes through [`crate::Supervised`].
    Piped,
    /// This process's own stream.
    Inherit,
}

/// Which way an extra pipe ([`Spec::pipe`]) carries bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    /// The child reads it; this process writes.
    ToChild,
    /// The child writes it; this process reads.
    FromChild,
}

/// The highest descriptor [`Spec::pipe`] accepts: the Windows C runtime's inherited table is
/// counted in bytes of a `u16` and libuv, whose layout it follows, stops at 255.
pub const MAX_PIPE_FD: u32 = 255;

/// A process to start. Built with chained setters; nothing runs until [`crate::spawn`] or
/// [`crate::run`]. The environment is inherited, with the changes listed here applied on top,
/// unless [`Spec::env_clear`] starts it empty.
#[derive(Debug, Clone)]
pub struct Spec {
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<OsString>,
    pub(crate) env: Vec<(OsString, Option<OsString>)>,
    pub(crate) clear_env: bool,
    pub(crate) cwd: Option<PathBuf>,
    pub(crate) stdin: Io,
    pub(crate) stdout: Io,
    pub(crate) stderr: Io,
    pub(crate) pipes: Vec<(u32, Flow)>,
    pub(crate) plain_batch_args: bool,
    pub(crate) memory_limit: Option<u64>,
}

impl Spec {
    /// A spec running `program` with no arguments and all three streams null.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            env: Vec::new(),
            clear_env: false,
            cwd: None,
            stdin: Io::Null,
            stdout: Io::Null,
            stderr: Io::Null,
            pipes: Vec::new(),
            plain_batch_args: false,
            memory_limit: None,
        }
    }

    /// Refuses to start a batch file (`.bat`, `.cmd`: `pnpm`, `npm` and `yarn` are such
    /// launchers on Windows) unless every argument is made of plain characters: ASCII letters
    /// and digits, space and `_ . : / \ = @ , + -`. A refused spawn fails with
    /// [`crate::ProcessError::BatchArgument`], naming the argument and the character, and
    /// starts nothing.
    ///
    /// Why: a batch file runs inside `cmd.exe`, the one shell a spec can reach. The standard
    /// library quotes the line it hands `cmd.exe`, but the launcher reads its arguments again
    /// in its own code (`%*` inside blocks, `CALL`), which that quoting does not cover; plain
    /// characters mean nothing to any of those readings (wiki: Runner plugin, Decisions 5).
    /// For a command the person or a project wrote, not for a plugin's own programs, whose
    /// arguments the standard library's quoting is left to carry.
    ///
    /// The batch file is recognised by the program's own name, as `CreateProcessW` does: give
    /// the path a `PATHEXT` search found (`C:\…\pnpm.cmd`); a bare `pnpm` is looked up by the
    /// standard library as `pnpm.exe` only. No effect outside Windows, nor on a program that
    /// is not a batch file. A spec with an extra pipe ([`Spec::pipe`]) or on a terminal refuses
    /// a batch file whatever its arguments.
    pub fn require_plain_batch_args(mut self) -> Self {
        self.plain_batch_args = true;
        self
    }

    /// Caps the commit charge of the whole tree at `bytes`, on Windows: the child's Job object
    /// carries `JOB_OBJECT_LIMIT_JOB_MEMORY`, so an allocation that would take the tree past it
    /// fails (most programs then end). A backstop between two readings of
    /// [`crate::MemoryMeter`], which the caller polls to act on its own cap first. No effect on
    /// Unix, where nothing caps a process group's memory without counting the address space it
    /// only reserves (`RLIMIT_AS`), far more than a runtime like Node uses: there the caller's
    /// polling is the cap.
    ///
    /// On Windows a spec with a memory limit is started by this crate's own command line, as one
    /// with an extra pipe is ([`Spec::pipe`]): `process-wrap` keeps its Job object to itself. So
    /// it refuses a batch file (`.bat`, `.cmd`) whatever its arguments.
    pub fn memory_limit(mut self, bytes: u64) -> Self {
        self.memory_limit = Some(bytes);
        self
    }

    /// The memory limit set with [`Spec::memory_limit`], for tests that check what a child is
    /// started under.
    pub fn memory_limit_bytes(&self) -> Option<u64> {
        self.memory_limit
    }

    /// Gives the child one more pipe, as its descriptor `fd` (3 and up), beside the standard
    /// streams; this process's end is taken with [`crate::Supervised::take_pipe`].
    ///
    /// Why: a channel no other program can reach, unlike a port (Chromium's
    /// `--remote-debugging-pipe` reads descriptor 3 and writes 4). Only the child gets the
    /// handle: on Unix the descriptor is put in place between fork and exec; on Windows it is
    /// handed through the C runtime's inherited descriptor table (`STARTUPINFO.lpReserved2`, as
    /// the MSVC runtime and libuv do), which a child built on that runtime reads as `fd`, and
    /// the child inherits only the handles listed for it. A descriptor below 3, above
    /// [`MAX_PIPE_FD`] or given twice makes the spawn fail. On Windows a spec with an extra pipe
    /// is started by this crate's own command line, which refuses a batch file (`.bat`,
    /// `.cmd`); without one, the standard library starts it, quoting a batch file's arguments
    /// for `cmd.exe` itself.
    pub fn pipe(mut self, fd: u32, flow: Flow) -> Self {
        self.pipes.push((fd, flow));
        self
    }

    /// Adds one argument. Arguments are visible to other local users in process lists:
    /// never pass a secret here, give it through stdin.
    pub fn arg(mut self, arg: impl AsRef<OsStr>) -> Self {
        self.args.push(arg.as_ref().to_owned());
        self
    }

    /// Adds several arguments (same warning as [`Spec::arg`]).
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.args
            .extend(args.into_iter().map(|a| a.as_ref().to_owned()));
        self
    }

    /// Sets an environment variable for the child.
    pub fn env(mut self, key: impl AsRef<OsStr>, value: impl AsRef<OsStr>) -> Self {
        self.env
            .push((key.as_ref().to_owned(), Some(value.as_ref().to_owned())));
        self
    }

    /// Removes an inherited environment variable from the child's environment.
    pub fn env_remove(mut self, key: impl AsRef<OsStr>) -> Self {
        self.env.push((key.as_ref().to_owned(), None));
        self
    }

    /// Starts the child from an empty environment: only the variables set with [`Spec::env`]
    /// reach it, none of this process's. For a program a plugin runs, whose environment is
    /// built, never inherited (wiki: Plugin sandbox › The clean environment).
    pub fn env_clear(mut self) -> Self {
        self.clear_env = true;
        self
    }

    /// Sets the child's working folder.
    pub fn cwd(mut self, dir: impl AsRef<Path>) -> Self {
        self.cwd = Some(dir.as_ref().to_owned());
        self
    }

    /// Connects standard input.
    pub fn stdin(mut self, io: Io) -> Self {
        self.stdin = io;
        self
    }

    /// Connects standard output.
    pub fn stdout(mut self, io: Io) -> Self {
        self.stdout = io;
        self
    }

    /// Connects standard error.
    pub fn stderr(mut self, io: Io) -> Self {
        self.stderr = io;
        self
    }

    /// The program, for messages.
    pub fn program(&self) -> &Path {
        &self.program
    }

    /// The arguments, for tests that check a command line carries no secret.
    pub fn arg_list(&self) -> &[OsString] {
        &self.args
    }

    /// The value `key` is set to by this spec, the last setting winning; `None` when it is
    /// not set or removed. For tests that check what a child is handed, without starting it.
    /// On Windows names are compared without case, as the spawn itself merges them.
    pub fn env_var(&self, key: impl AsRef<OsStr>) -> Option<&OsStr> {
        let key = key.as_ref();
        let same = |k: &OsStr| {
            if cfg!(windows) {
                k.eq_ignore_ascii_case(key)
            } else {
                k == key
            }
        };
        self.env
            .iter()
            .rev()
            .find(|(k, _)| same(k))
            .and_then(|(_, v)| v.as_deref())
    }
}

impl Io {
    pub(crate) fn stdio(self) -> std::process::Stdio {
        match self {
            Io::Null => std::process::Stdio::null(),
            Io::Piped => std::process::Stdio::piped(),
            Io::Inherit => std::process::Stdio::inherit(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_looked_up_as_the_spawn_merges_it() {
        let spec = Spec::new("x").env("anthropic_api_key", "k");
        let found = spec.env_var("ANTHROPIC_API_KEY");
        if cfg!(windows) {
            assert_eq!(found, Some("k".as_ref()), "Windows names have no case");
        } else {
            assert_eq!(found, None);
        }
        assert_eq!(spec.env_var("anthropic_api_key"), Some("k".as_ref()));
    }
}
