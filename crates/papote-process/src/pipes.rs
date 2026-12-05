//! Extra pipes beyond the standard streams ([`crate::Spec::pipe`]): the checks both platforms
//! share, and the Unix way of putting a pipe at its descriptor in the child.

use crate::spec::{Flow, MAX_PIPE_FD};
use std::io;

/// Refuses a descriptor below 3 (the standard streams have their own setters), above
/// [`MAX_PIPE_FD`], or given twice.
pub(crate) fn check(pipes: &[(u32, Flow)]) -> io::Result<()> {
    for (i, (fd, _)) in pipes.iter().enumerate() {
        if *fd < 3 || *fd > MAX_PIPE_FD {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("an extra pipe must be descriptor 3 to {MAX_PIPE_FD}, not {fd}"),
            ));
        }
        if pipes[..i].iter().any(|(other, _)| other == fd) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("descriptor {fd} is given two pipes"),
            ));
        }
    }
    Ok(())
}

/// This process's end of an extra pipe, read or written through the runtime's blocking pool
/// (an anonymous pipe has no readiness to wait on, on Windows).
pub(crate) fn into_async(file: std::fs::File) -> tokio::fs::File {
    tokio::fs::File::from_std(file)
}

#[cfg(unix)]
#[allow(
    unsafe_code,
    reason = "moving a descriptor between fork and exec has no safe wrapper; each block says why it holds"
)]
pub(crate) mod unix {
    //! Each pipe is made close-on-exec, its child end moved above every descriptor asked for,
    //! and `dup2`'d onto its descriptor between fork and exec: only that copy, without
    //! close-on-exec, survives into the program.

    use crate::spec::Flow;
    use std::fs::File;
    use std::io;
    use std::os::fd::{AsRawFd, OwnedFd, RawFd};

    /// The pipes of one spawn: this process's ends by descriptor, and the child's ends to put
    /// in place. The child's ends are closed here once the spawn is done (by dropping this).
    #[derive(Debug, Default)]
    pub(crate) struct Prepared {
        pub(crate) ours: Vec<(u32, File)>,
        theirs: Vec<(OwnedFd, RawFd)>,
    }

    impl Prepared {
        /// Opens one pipe per entry of `pipes` (already checked).
        pub(crate) fn new(pipes: &[(u32, Flow)]) -> io::Result<Self> {
            let above = pipes.iter().map(|(fd, _)| *fd).max().unwrap_or(2) as RawFd + 1;
            let mut prepared = Self::default();
            for (fd, flow) in pipes {
                let (reader, writer) = io::pipe()?;
                let (ours, theirs): (OwnedFd, OwnedFd) = match flow {
                    Flow::ToChild => (writer.into(), reader.into()),
                    Flow::FromChild => (reader.into(), writer.into()),
                };
                // SAFETY: `theirs` is a descriptor we own and keep open for the call;
                // F_DUPFD_CLOEXEC returns a new descriptor or -1.
                let moved =
                    unsafe { libc::fcntl(theirs.as_raw_fd(), libc::F_DUPFD_CLOEXEC, above) };
                if moved < 0 {
                    return Err(io::Error::last_os_error());
                }
                // SAFETY: `moved` was just returned by fcntl and nothing else owns it.
                let moved = unsafe { <OwnedFd as std::os::fd::FromRawFd>::from_raw_fd(moved) };
                prepared.ours.push((*fd, File::from(ours)));
                prepared.theirs.push((moved, *fd as RawFd));
            }
            Ok(prepared)
        }

        /// What the child runs between fork and exec: each `dup2`. Only async-signal-safe
        /// calls; no allocation.
        pub(crate) fn installer(&self) -> impl FnMut() -> io::Result<()> + Send + Sync + 'static {
            let moves: Vec<(RawFd, RawFd)> = self
                .theirs
                .iter()
                .map(|(fd, target)| (fd.as_raw_fd(), *target))
                .collect();
            move || {
                for (from, to) in &moves {
                    // SAFETY: both are plain descriptor numbers; `from` is open in the child
                    // (inherited from the fork) and never equals `to`, being above them all.
                    if unsafe { libc::dup2(*from, *to) } < 0 {
                        return Err(io::Error::last_os_error());
                    }
                }
                Ok(())
            }
        }
    }
}
