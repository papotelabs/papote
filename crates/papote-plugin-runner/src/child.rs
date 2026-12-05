//! A program a plugin started ([`crate::programs::spawn`]), as the runner holds it: the pipes
//! the plugin writes and reads through, and a supervisor task that owns the process.
//!
//! The supervisor waits for the first of three things: the program exits, its timeout passes,
//! or the plugin kills it (`child.kill`, or the child dropped: by the plugin, or with the
//! component's store after a trap or a timeout). Then it kills the **whole tree** (Job object
//! on Windows, process group elsewhere, through `papote-process`), which also closes every copy
//! of the pipes so reads end; removes the run's home and temporary folders; frees the run's
//! place among the [`MAX_RUNS`](crate::broker::MAX_RUNS); reports the end to the core; and
//! only then publishes how it ended, so `wait` and `kill` return with all of that done.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use papote_core::plugin::activity::{ActivityInterface, ActivityOutcome};
use papote_process::{ChildStderr, ChildStdin, ChildStdout, Supervised};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, oneshot, watch};

use crate::broker::Broker;

/// The most bytes one read returns.
pub const READ_MAX: usize = 1 << 20;

/// How a program ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ended {
    /// Its exit code; `None` when it was killed or ended by a signal.
    pub exit_code: Option<i32>,
    /// Killed at its timeout.
    pub timed_out: bool,
    /// Killed by the plugin.
    pub killed: bool,
}

/// Which output to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Output {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// What the supervisor needs besides the process: the reports, the run's folder to remove,
/// its place among the runs, and its time limit.
pub struct Supervision {
    /// Where the end is reported.
    pub broker: Arc<Broker>,
    /// The granted name, for the report.
    pub name: String,
    /// The run's folder (its home and temporary folders), removed at the end.
    pub base: PathBuf,
    /// The run's place among the runs, freed at the end.
    pub permit: OwnedSemaphorePermit,
    /// After this the tree is killed.
    pub timeout: Duration,
}

/// A started program, as the plugin's `child` resource. Dropping it kills the program's tree
/// if it still runs (the kill sender is dropped, which the supervisor takes as a kill).
pub struct Child {
    stdin: Option<ChildStdin>,
    stdout: Option<ChildStdout>,
    stderr: Option<ChildStderr>,
    kill: Option<oneshot::Sender<()>>,
    ended: watch::Receiver<Option<Ended>>,
    /// Bytes the plugin read of its outputs, for the end's report.
    read: Arc<AtomicU64>,
}

impl Child {
    /// Takes `process`'s pipes and hands the process to a supervisor task.
    pub fn start(mut process: Supervised, supervision: Supervision) -> Self {
        let (kill_tx, kill_rx) = oneshot::channel();
        let (ended_tx, ended_rx) = watch::channel(None);
        let read = Arc::new(AtomicU64::new(0));
        let child = Self {
            stdin: process.take_stdin(),
            stdout: process.take_stdout(),
            stderr: process.take_stderr(),
            kill: Some(kill_tx),
            ended: ended_rx,
            read: read.clone(),
        };
        tokio::spawn(supervise(process, kill_rx, ended_tx, supervision, read));
        child
    }

    /// Its three pipes, taken (for a run to completion, which reads them itself).
    pub fn take_pipes(&mut self) -> (Option<ChildStdin>, Option<ChildStdout>, Option<ChildStderr>) {
        (self.stdin.take(), self.stdout.take(), self.stderr.take())
    }

    /// Counts `bytes` read through pipes taken with [`Child::take_pipes`].
    pub fn count(&self, bytes: u64) {
        self.read.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Writes all of `bytes` to its input.
    pub async fn write(&mut self, bytes: &[u8]) -> Result<(), String> {
        let pipe = self.stdin.as_mut().ok_or("its input is closed")?;
        let written = async {
            pipe.write_all(bytes).await?;
            pipe.flush().await
        };
        written.await.map_err(|e| {
            self.stdin = None;
            format!("it stopped reading its input: {e}")
        })
    }

    /// Closes its input.
    pub fn close_stdin(&mut self) {
        self.stdin = None;
    }

    /// Up to `max` bytes of `which` (at least one, at most [`READ_MAX`]) as soon as some come,
    /// waiting at most `wait`: empty when none came, `None` at the end of the stream.
    pub async fn read(&mut self, which: Output, max: u32, wait: Duration) -> Option<Vec<u8>> {
        let got = match which {
            Output::Stdout => read_some(&mut self.stdout, max, wait).await,
            Output::Stderr => read_some(&mut self.stderr, max, wait).await,
        };
        if let Some(bytes) = &got {
            self.count(bytes.len() as u64);
        }
        got
    }

    /// How it ended, if it has (its tree killed, its folders removed).
    pub fn status(&self) -> Option<Ended> {
        *self.ended.borrow()
    }

    /// Waits for it to end, its tree to be killed and its folders removed.
    pub async fn wait(&mut self) -> Ended {
        let ended = self.ended.wait_for(Option::is_some).await.map(|e| *e);
        match ended {
            Ok(Some(ended)) => ended,
            // The supervisor is gone without a word (the runtime is shutting down).
            _ => Ended {
                exit_code: None,
                timed_out: false,
                killed: true,
            },
        }
    }

    /// Kills its tree, then waits as [`Child::wait`] does. Once it ended, says how.
    pub async fn kill(&mut self) -> Ended {
        if let Some(kill) = self.kill.take() {
            // Gone already when it ended: nothing to kill then.
            let _ = kill.send(());
        }
        self.stdin = None;
        self.wait().await
    }
}

/// One read of `slot`'s pipe, as [`Child::read`] says; the pipe is let go at its end.
async fn read_some<R: AsyncRead + Unpin>(
    slot: &mut Option<R>,
    max: u32,
    wait: Duration,
) -> Option<Vec<u8>> {
    let pipe = slot.as_mut()?;
    let max = usize::try_from(max).unwrap_or(READ_MAX).clamp(1, READ_MAX);
    let mut buf = vec![0u8; max];
    // `timeout` polls the read first, so a wait of 0 still takes what is there.
    match tokio::time::timeout(wait, pipe.read(&mut buf)).await {
        Err(_) => Some(Vec::new()),
        Ok(Ok(0)) => {
            *slot = None;
            None
        }
        Ok(Ok(n)) => {
            buf.truncate(n);
            Some(buf)
        }
        Ok(Err(e)) => {
            eprintln!("runner: reading a program's output: {e}");
            *slot = None;
            None
        }
    }
}

async fn supervise(
    mut process: Supervised,
    kill: oneshot::Receiver<()>,
    ended: watch::Sender<Option<Ended>>,
    s: Supervision,
    read: Arc<AtomicU64>,
) {
    let mut how = Ended {
        exit_code: None,
        timed_out: false,
        killed: false,
    };
    let mut stopping = s.broker.stopping.subscribe();
    let mut stopped = false;
    tokio::select! {
        status = process.wait() => match status {
            Ok(status) => how.exit_code = status.code(),
            Err(e) => eprintln!("runner: waiting for {}: {e}", s.name),
        },
        // A send, or the child dropped: either way the plugin is done with it.
        _ = kill => how.killed = true,
        () = tokio::time::sleep(s.timeout) => how.timed_out = true,
        // The runner is ending: no program outlives it.
        _ = stopping.wait_for(|on| *on) => {
            how.killed = true;
            stopped = true;
        }
    }
    // The rest of the tree goes either way; that closes every copy of the pipes, so a
    // grandchild holding the output cannot keep a reader waiting.
    if let Err(e) = process.kill().await
        && (how.killed || how.timed_out)
    {
        eprintln!("runner: killing {}: {e}", s.name);
    }
    drop(process);
    remove_folder(&s.base).await;
    drop(s.permit);
    let reason = match (how.timed_out, how.killed, how.exit_code) {
        _ if stopped => "the runner stopped, its tree killed".to_owned(),
        (true, _, _) => "timed out, its tree killed".to_owned(),
        (_, true, _) => "killed by the plugin, its tree with it".to_owned(),
        (_, _, Some(code)) => format!("exit {code}"),
        _ => "ended by a signal".to_owned(),
    };
    s.broker.report(
        ActivityInterface::Process,
        s.name.clone(),
        ActivityOutcome::Allowed,
        read.load(Ordering::Relaxed),
        Some(reason),
    );
    // No receiver left (the child dropped) is fine: the work is done.
    let _ = ended.send(Some(how));
}

/// Kills every program still running, and those started from now on are refused: the runner
/// is ending (its input closed, it failed, or it was asked to stop). Waits, at most `limit`,
/// for each supervisor to be done (tree killed, folder removed, end reported).
///
/// Needed on Unix, where each program leads a process group of its own: the host's kill of
/// the runner's group does not reach them, and the runner ends by `exit`, which runs no
/// destructor. On Windows the runner's Job object holds theirs, so they die with it anyway;
/// this still removes their folders and reports their end.
pub async fn stop_all(broker: &Broker, limit: Duration) {
    broker.stopping.send_replace(true);
    let all = u32::try_from(crate::broker::MAX_RUNS).unwrap_or(u32::MAX);
    match tokio::time::timeout(limit, broker.runs.acquire_many(all)).await {
        // Kept until the runner exits: no run starts after this.
        Ok(Ok(permits)) => permits.forget(),
        Ok(Err(_)) => {}
        Err(_) => eprintln!(
            "runner: programs still ending after {} ms",
            limit.as_millis()
        ),
    }
}

/// Removes a run's folder, trying again for a moment: on Windows the processes of a killed
/// tree may hold files in it a few milliseconds after the kill returned.
pub async fn remove_folder(base: &Path) {
    let mut last = None;
    for _ in 0..40 {
        match tokio::fs::remove_dir_all(base).await {
            Ok(()) => return,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return,
            Err(e) => last = Some(e),
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    if let Some(e) = last {
        eprintln!("runner: cannot remove {}: {e}", base.display());
    }
}
