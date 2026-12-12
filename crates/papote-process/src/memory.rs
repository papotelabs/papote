//! How much memory a started tree holds ([`MemoryMeter`]). This crate measures; the caller
//! decides what a figure means (a cap, a kill, a failure).

use crate::ProcessError;

/// Reads the memory of one started tree, apart from its [`crate::Supervised`]: a task can poll
/// it while another owns the child. It never keeps the tree alive: once the child is dropped,
/// it reads nothing.
///
/// What it measures, by platform:
///
/// - **Windows**: the commit charge (private bytes) of the tree's processes, the quantity
///   [`crate::Spec::memory_limit`] caps. The tree is the child's Job object when this crate
///   created it (a spec with a memory limit or an extra pipe); otherwise the child and the
///   processes under it, by the parent each names.
/// - **Linux, macOS**: the resident set of the child's process group.
#[derive(Debug, Clone)]
pub struct MemoryMeter(Source);

#[derive(Debug, Clone)]
enum Source {
    /// A Job object this crate created, held weakly.
    #[cfg(windows)]
    Job(std::sync::Weak<std::os::windows::io::OwnedHandle>),
    /// A child started by `process-wrap`: its id, the root of the tree.
    #[cfg(windows)]
    Tree(u32),
    /// The child's process group.
    #[cfg(unix)]
    Group(libc::pid_t),
    /// The child had ended when the meter was made.
    Gone,
}

impl MemoryMeter {
    #[cfg(windows)]
    pub(crate) fn job(job: &std::sync::Arc<std::os::windows::io::OwnedHandle>) -> Self {
        Self(Source::Job(std::sync::Arc::downgrade(job)))
    }

    /// The meter of the tree under process `pid` (Windows) or of the group `pid` leads (Unix);
    /// nothing when it has ended.
    pub(crate) fn rooted_at(pid: Option<u32>) -> Self {
        let Some(pid) = pid else {
            return Self(Source::Gone);
        };
        #[cfg(windows)]
        let source = Source::Tree(pid);
        #[cfg(unix)]
        let source = libc::pid_t::try_from(pid).map_or(Source::Gone, Source::Group);
        Self(source)
    }

    /// The bytes the tree holds now; 0 once it is gone. It lists the system's or the job's
    /// processes and reads each: a few milliseconds of blocking calls, to run off the async
    /// threads (`spawn_blocking`) when polled.
    pub fn used(&self) -> Result<u64, ProcessError> {
        Ok(match &self.0 {
            #[cfg(windows)]
            Source::Job(job) => match job.upgrade() {
                Some(job) => crate::windows::memory::of_job(&job)?,
                None => 0,
            },
            #[cfg(windows)]
            Source::Tree(root) => crate::windows::memory::of_tree(*root)?,
            #[cfg(unix)]
            Source::Group(group) => crate::unix::memory::of_group(*group)?,
            Source::Gone => 0,
        })
    }

    /// The most the tree has held at once, where the OS keeps that figure: a Job object this
    /// crate created (Windows). It sees a peak between two readings of [`MemoryMeter::used`],
    /// such as the one that met [`crate::Spec::memory_limit`]. `None` elsewhere, and once the
    /// tree is gone.
    pub fn peak(&self) -> Result<Option<u64>, ProcessError> {
        Ok(match &self.0 {
            #[cfg(windows)]
            Source::Job(job) => match job.upgrade() {
                Some(job) => Some(crate::windows::memory::peak_of_job(&job)?),
                None => None,
            },
            _ => None,
        })
    }
}
