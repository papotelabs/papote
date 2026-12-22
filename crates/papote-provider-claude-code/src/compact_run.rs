//! The process of Claude Code's own compaction ([`crate::compact`]), run to its end under the
//! segments' memory cap (`claudeMaxMemoryMb`, wiki: Claude Code provider › Limits): the same
//! [`crate::memory::Watch`] reads its tree every `POLL` (two seconds) and a reading past the cap
//! kills it,
//! and on Windows its Job object refuses an allocation past the cap ([`Spec::memory_limit`]).
//!
//! It starts no tool and no MCP server, so nothing outside `claude` holds its stdout: the
//! reading ends with `claude`, and the timeout bounds one that never does.

use crate::memory::new_watch;
use crate::segment::Item;
use papote_core::process_owners::Registration;
use papote_process::{Io, ProcessError, Spec, spawn};
use papote_provider_cli_common::guard::AbortOnDrop;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::sync::mpsc;

/// How a compaction's process ended. Its tree is gone in every case.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Ran {
    /// Its output ended.
    Printed {
        /// What it printed, up to the bytes kept.
        stdout: Vec<u8>,
        /// Its tree came within a tenth of the cap (`Watch::reached`): on Windows `claude`
        /// then ends early when the Job object refused an allocation.
        near_cap: bool,
    },
    /// A reading of its tree's memory passed the cap: killed.
    OverMemory,
    /// It ran past the timeout: killed.
    TooLong,
}

/// Bytes read from `claude`'s stdout at a time.
const READ_CHUNK: usize = 8192;

/// Runs `spec` with `input` on its stdin (a few bytes: they fit the pipe whether or not it
/// reads them), stdout piped, stderr dropped, its tree capped at `cap` bytes, for at most
/// `limit`, keeping `keep` bytes of stdout. `owned` registers its pid as the process owners'
/// row, held until its tree is killed.
pub(crate) async fn run(
    spec: &Spec,
    input: &[u8],
    cap: u64,
    limit: Duration,
    keep: usize,
    owned: impl FnOnce(Option<u32>) -> Registration,
) -> Result<Ran, ProcessError> {
    let spec = spec
        .clone()
        .stdin(Io::Piped)
        .stdout(Io::Piped)
        .stderr(Io::Null)
        .memory_limit(cap);
    let mut child = spawn(&spec)?;
    let registration = owned(child.id());
    let stdout = child.take_stdout();
    if let Some(mut stdin) = child.take_stdin() {
        // Closing stdin says the input is whole. A child that never reads it is no error.
        let _ = stdin.write_all(input).await;
        let _ = stdin.shutdown().await;
    }
    let mut watch = new_watch(cap);
    // One report at most: the watch ends with it.
    let (tx, mut over) = mpsc::channel(1);
    // Tied to this run: a run cancelled mid-way (its caller dropped) ends the watch too.
    let watching = AbortOnDrop(watch.start(child.memory_meter(), tx));
    let ended = settle(stdout, &mut over, limit, keep).await;
    // While the tree lives: on Windows the Job object's peak goes with it.
    let near_cap = watch.reached();
    drop(watching);
    // Exited, over the cap or too long: the rest of the tree goes either way.
    let _ = child.kill().await;
    drop(registration);
    Ok(match ended? {
        // The watch read the tree over the cap as its output ended.
        Ran::Printed { .. } if watch.tripped().is_some() => Ran::OverMemory,
        Ran::Printed { stdout, .. } => Ran::Printed { stdout, near_cap },
        other => other,
    })
}

/// Reads `stdout` to its end, keeping `keep` bytes, unless the watch reports the tree over
/// its cap on `over` first ([`Ran::OverMemory`]) or `limit` passes ([`Ran::TooLong`]).
/// [`Ran::Printed::near_cap`] is left false: the caller reads it off its watch.
pub(crate) async fn settle<R: AsyncRead + Unpin>(
    stdout: Option<R>,
    over: &mut mpsc::Receiver<Item>,
    limit: Duration,
    keep: usize,
) -> Result<Ran, ProcessError> {
    let raced = async {
        tokio::select! {
            read = read_kept(stdout, keep) => read.map(|stdout| Ran::Printed {
                stdout,
                near_cap: false,
            }),
            Some(Item::OverMemory(_)) = over.recv() => Ok(Ran::OverMemory),
        }
    };
    tokio::time::timeout(limit, raced)
        .await
        .unwrap_or(Ok(Ran::TooLong))
}

/// The first `keep` bytes of `pipe`, read to its end so the child never blocks on a full pipe.
async fn read_kept<R: AsyncRead + Unpin>(
    pipe: Option<R>,
    keep: usize,
) -> Result<Vec<u8>, ProcessError> {
    let Some(mut pipe) = pipe else {
        return Ok(Vec::new());
    };
    let mut kept = Vec::new();
    // On the heap: held across the await, an array would sit inline in every future above it,
    // which an unoptimised build copies in each poll frame up the chain.
    let mut buf = vec![0u8; READ_CHUNK];
    loop {
        let n = pipe.read(&mut buf).await?;
        if n == 0 {
            return Ok(kept);
        }
        let room = keep.saturating_sub(kept.len()).min(n);
        kept.extend_from_slice(&buf[..room]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::Readings;
    use papote_core::process_owners::{ProcessOwner, ProcessOwners};
    use std::sync::Arc;
    use tokio::io::{AsyncWriteExt, duplex};

    const MIB: u64 = 1024 * 1024;
    const LONG: Duration = Duration::from_secs(20);

    #[tokio::test]
    async fn an_output_that_ends_is_kept_up_to_its_cap() {
        let (mut writer, reader) = duplex(64);
        let (_tx, mut over) = mpsc::channel(1);
        let writing = tokio::spawn(async move {
            writer.write_all(b"0123456789").await.expect("written");
        });
        let ran = settle(Some(reader), &mut over, LONG, 4)
            .await
            .expect("read");
        writing.await.expect("the writer ended");
        let stdout = b"0123".to_vec();
        let near_cap = false;
        assert_eq!(ran, Ran::Printed { stdout, near_cap });
    }

    #[tokio::test]
    async fn a_process_under_its_cap_runs_to_its_end() {
        // This test binary refuses the flag and exits: started as a compaction is, under a
        // memory limit (on Windows, papote-process's own spawn path in a Job object).
        let program = std::env::current_exe().expect("the test binary's path");
        let spec = Spec::new(program).arg("--no-such-flag-of-the-test-binary");
        let owners = ProcessOwners::new(Arc::new(papote_core::fakes::FakeClock::default()));
        let registered = Arc::new(std::sync::Mutex::new(Vec::new()));
        let owned = |pid: Option<u32>| {
            let registration = owners.register(pid, ProcessOwner::ServerChild);
            if let Ok(mut seen) = registered.lock() {
                seen.extend(owners.snapshot());
            }
            registration
        };
        let ran = run(&spec, b"/compact", 4096 * MIB, LONG, 64, owned)
            .await
            .expect("it starts");
        let seen = registered.lock().expect("not poisoned").len();
        assert_eq!(seen, 1, "registered once it was spawned");
        assert!(owners.snapshot().is_empty(), "and gone once it ended");
        assert!(
            matches!(
                ran,
                Ran::Printed {
                    near_cap: false,
                    ..
                }
            ),
            "{ran:?}"
        );
    }

    #[tokio::test]
    async fn the_watch_over_the_cap_ends_a_compaction_still_printing() {
        // Its output never ends: only the watch can end it.
        let (_writer, reader) = duplex(64);
        let (tx, mut over) = mpsc::channel(1);
        let readings = Arc::new(Readings::default());
        let reads = || Ok(5000 * MIB);
        let every = Duration::from_millis(1);
        tokio::spawn(crate::memory::watch(
            reads,
            4096 * MIB,
            every,
            readings.clone(),
            tx,
        ));
        let ran = settle(Some(reader), &mut over, LONG, 64)
            .await
            .expect("ran");
        assert_eq!(ran, Ran::OverMemory);
        let over = readings.over().load(std::sync::atomic::Ordering::SeqCst);
        assert_eq!(over, 5000 * MIB);
    }

    /// A compaction's future holds no read buffer: held across the await, an array sits inline
    /// in every future above it, which an unoptimised build copies in each poll frame.
    #[test]
    fn a_compactions_future_stays_small() {
        let spec = Spec::new("program");
        let owners = ProcessOwners::new(Arc::new(papote_core::fakes::FakeClock::default()));
        let owned = |pid| owners.register(pid, ProcessOwner::ServerChild);
        let size = std::mem::size_of_val(&run(&spec, b"", MIB, LONG, 1, owned));
        assert!(size < READ_CHUNK, "a compaction's future is {size} bytes");
    }

    /// A process that outlives the test unless its tree is killed.
    fn sleeper() -> Spec {
        if cfg!(windows) {
            Spec::new("ping.exe").args(["-n", "60", "127.0.0.1"])
        } else {
            Spec::new("sleep").args(["60"])
        }
    }

    #[tokio::test]
    async fn a_cancelled_compaction_leaves_no_memory_watch_polling() {
        let metrics = tokio::runtime::Handle::current().metrics();
        let owners = ProcessOwners::detached();
        let spec = sleeper();
        let running = tokio::spawn(async move {
            let owned = |pid| owners.register(pid, ProcessOwner::ServerChild);
            let _ = run(&spec, b"", 4096 * MIB, LONG, 64, owned).await;
        });
        // The run's task, and the watch it started.
        let started = async {
            while metrics.num_alive_tasks() < 2 {
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(LONG, started)
            .await
            .expect("the watch started");
        running.abort();
        let _ = running.await;
        let gone = async {
            while metrics.num_alive_tasks() > 0 {
                tokio::task::yield_now().await;
            }
        };
        tokio::time::timeout(LONG, gone)
            .await
            .expect("the watch ended with the cancelled run");
    }

    #[tokio::test]
    async fn a_watch_under_the_cap_lets_it_run_to_the_timeout() {
        let (_writer, reader) = duplex(64);
        let (tx, mut over) = mpsc::channel(1);
        let readings = Arc::new(Readings::default());
        let every = Duration::from_millis(1);
        let reads = || Ok(100 * MIB);
        let watching = crate::memory::watch(reads, 4096 * MIB, every, readings, tx);
        tokio::spawn(watching);
        let limit = Duration::from_millis(200);
        let ran = settle(Some(reader), &mut over, limit, 64)
            .await
            .expect("ran");
        assert_eq!(ran, Ran::TooLong);
    }
}
