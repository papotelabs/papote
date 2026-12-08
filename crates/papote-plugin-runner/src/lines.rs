//! The runner's stdout, the channel to the core: whole lines, never interleaved, written by a
//! thread of their own.
//!
//! Lines are sent from async code everywhere (answers, `activity` reports, the runner's
//! requests, the component's `host.notify`). A write blocks when the core is slow to read and
//! the pipe is full; done in place, it would block the runtime's worker threads, the router of
//! stdin among them. So [`Lines::send`] only queues the line, in order, and the writer thread
//! does the blocking write. The queue is unbounded for the runner's own lines, which the
//! runner's work bounds; the component's notifications, which it could send in a tight loop,
//! are dropped once the core is behind by [`NOTIFY_BACKLOG`] ([`Lines::send_unless_behind`]).

use std::io::Write;
use std::sync::Arc;
#[cfg(test)]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use papote_core::plugin::mcp::MAX_LINE;

/// How far behind the core may be, in bytes queued, before the component's notifications are
/// dropped: four lines of the largest size.
pub const NOTIFY_BACKLOG: usize = 4 * MAX_LINE;

/// Writes whole lines to the channel to the core. Shared by the stdin loop (answers), the host
/// functions (notifications) and the reports, so lines never interleave.
#[derive(Clone)]
pub struct Lines(Arc<Out>);

enum Out {
    /// Written by a thread of its own, in the order queued.
    Queued(Queue),
    /// Written by the caller, at once: for tests that read what was written right after.
    #[cfg(test)]
    Direct(Mutex<Box<dyn Write + Send>>),
}

impl Out {
    /// The writer thread's queue; none for lines written at once.
    fn queue(&self) -> Option<&Queue> {
        match self {
            Self::Queued(q) => Some(q),
            #[cfg(test)]
            Self::Direct(_) => None,
        }
    }
}

struct Queue {
    jobs: Sender<Job>,
    /// The bytes queued and not yet written.
    behind: Arc<AtomicUsize>,
    /// Set once a write failed: the core is gone.
    broken: Arc<AtomicBool>,
}

enum Job {
    Line(Vec<u8>),
    /// Answered once every line queued before it is written.
    Drained(Sender<()>),
}

impl Lines {
    /// The runner's own stdout.
    pub fn stdout() -> Self {
        Self::queued(Box::new(std::io::stdout()))
    }

    /// Lines written to `out` by a thread of their own.
    pub fn queued(mut out: Box<dyn Write + Send>) -> Self {
        let (jobs, todo) = channel::<Job>();
        let behind = Arc::new(AtomicUsize::new(0));
        let broken = Arc::new(AtomicBool::new(false));
        let (left, failed) = (behind.clone(), broken.clone());
        std::thread::spawn(move || {
            for job in todo {
                match job {
                    Job::Line(line) => {
                        if !failed.load(Ordering::SeqCst)
                            && let Err(e) = out.write_all(&line).and_then(|()| out.flush())
                        {
                            eprintln!("runner: the channel to the core is broken: {e}");
                            failed.store(true, Ordering::SeqCst);
                        }
                        left.fetch_sub(line.len(), Ordering::SeqCst);
                    }
                    Job::Drained(done) => {
                        let _ = done.send(());
                    }
                }
            }
        });
        Self(Arc::new(Out::Queued(Queue {
            jobs,
            behind,
            broken,
        })))
    }

    /// Lines kept in memory, for tests.
    #[cfg(test)]
    pub fn captured() -> (Self, Captured) {
        let captured = Captured::default();
        let out = Out::Direct(Mutex::new(Box::new(captured.clone())));
        (Self(Arc::new(out)), captured)
    }

    /// Lines written to `out`, at once, for tests (a broken channel).
    #[cfg(test)]
    pub fn from_writer(out: Box<dyn Write + Send>) -> Self {
        Self(Arc::new(Out::Direct(Mutex::new(out))))
    }

    /// Lines thrown away, for tests.
    #[cfg(test)]
    pub fn sink() -> Self {
        Self::from_writer(Box::new(std::io::sink()))
    }

    /// Sends `line` and a newline. Never blocks on the core: the line is queued. A broken
    /// channel means the core is gone: the error is returned (from the line after the write
    /// that failed) and the caller ends the runner.
    pub fn send(&self, line: &str) -> std::io::Result<()> {
        self.send_unless_behind(line, usize::MAX).map(|_| ())
    }

    /// As [`Lines::send`], unless the core is behind by more than `backlog` bytes: then the line
    /// is dropped and `Ok(false)` answered.
    pub fn send_unless_behind(&self, line: &str, backlog: usize) -> std::io::Result<bool> {
        let mut bytes = Vec::with_capacity(line.len() + 1);
        bytes.extend_from_slice(line.as_bytes());
        bytes.push(b'\n');
        match &*self.0 {
            Out::Queued(q) => {
                if q.broken.load(Ordering::SeqCst) {
                    return Err(gone());
                }
                if q.behind.load(Ordering::SeqCst) > backlog {
                    return Ok(false);
                }
                q.behind.fetch_add(bytes.len(), Ordering::SeqCst);
                q.jobs.send(Job::Line(bytes)).map_err(|_| gone())?;
                Ok(true)
            }
            #[cfg(test)]
            Out::Direct(out) => {
                let mut out = out.lock().unwrap_or_else(|p| p.into_inner());
                out.write_all(&bytes)?;
                out.flush()?;
                Ok(true)
            }
        }
    }

    /// Waits, at most `limit`, until every line queued so far is written: before the runner
    /// exits, so its last lines reach the core. Blocking.
    pub fn drain(&self, limit: Duration) {
        let Some(q) = self.0.queue() else {
            return;
        };
        let (done, wait) = channel();
        if q.jobs.send(Job::Drained(done)).is_ok() {
            let _ = wait.recv_timeout(limit);
        }
    }
}

/// Drains its [`Lines`] when dropped, for at most its limit: however the runner ends, failed
/// start included, the lines it queued reach the core first.
pub struct DrainOnDrop(pub Lines, pub Duration);

impl Drop for DrainOnDrop {
    fn drop(&mut self) {
        self.0.drain(self.1);
    }
}

fn gone() -> std::io::Error {
    std::io::Error::new(
        std::io::ErrorKind::BrokenPipe,
        "the channel to the core is closed",
    )
}

/// What [`Lines::captured`] wrote.
#[cfg(test)]
#[derive(Clone, Default)]
pub struct Captured(Arc<Mutex<Vec<u8>>>);

#[cfg(test)]
impl Captured {
    /// The lines written so far.
    pub fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().map(|b| b.clone()).unwrap_or_default();
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

#[cfg(test)]
impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        if let Ok(mut b) = self.0.lock() {
            b.extend_from_slice(buf);
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc::Receiver;
    use std::time::Instant;

    /// A core that does not read: each write waits until the test lets it through.
    struct Stuck(Mutex<Receiver<()>>, Captured);

    impl Write for Stuck {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            let _ = self.0.lock().map(|r| r.recv());
            self.1.write(buf)
        }

        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn a_core_that_does_not_read_blocks_no_sender_and_bounds_the_notifications() {
        let (go, stuck) = channel();
        let captured = Captured::default();
        let lines = Lines::queued(Box::new(Stuck(Mutex::new(stuck), captured.clone())));
        let started = Instant::now();
        for n in 0..3 {
            assert!(lines.send(&format!("line {n}")).is_ok());
        }
        assert!(started.elapsed() < Duration::from_secs(1), "a send waited");
        // The core is behind by three lines: a notification over that backlog is dropped, the
        // runner's own lines still go.
        assert_eq!(lines.send_unless_behind("dropped", 10).ok(), Some(false));
        assert_eq!(lines.send_unless_behind("kept", 1000).ok(), Some(true));
        for _ in 0..5 {
            let _ = go.send(());
        }
        lines.drain(Duration::from_secs(5));
        assert_eq!(
            captured.lines(),
            ["line 0", "line 1", "line 2", "kept"],
            "in order, nothing lost"
        );
    }

    #[test]
    fn a_broken_channel_is_an_error_for_the_next_line() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
                Err(std::io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let lines = Lines::queued(Box::new(Broken));
        assert!(lines.send("first").is_ok(), "queued");
        lines.drain(Duration::from_secs(5));
        assert!(lines.send("second").is_err());
    }
}
