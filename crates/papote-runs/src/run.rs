//! One run: its process tree, the two tasks reading its pipes into the ring, and the task that
//! waits for its exit or a stop (wiki: Runner plugin, Runs; Logs and history).

use crate::RunError;
use crate::decode::Utf8Pieces;
use crate::ring::{Chunk, LogRead, LogRing, Stream};
use crate::state::{Owner, RunInfo, RunState, StoppedBy};
use papote_core::ids::ScriptRunId;
use papote_core::time::Clock;
use papote_process::{Io, Spec, Supervised};
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::sync::watch;
use tokio::task::JoinHandle;

/// How long a stopped program has on Unix between `SIGTERM` to its group and the kill. On
/// Windows a stop kills at once: a program started without a console cannot be sent Ctrl+C.
pub const STOP_GRACE: Duration = Duration::from_secs(3);

/// How long, once the first process has exited, the pipes may take to close. A process it
/// left behind that still holds them is killed with the rest of the tree after this.
const EXIT_DRAIN: Duration = Duration::from_secs(1);

/// The most bytes read from a pipe at a time.
const READ_BYTES: usize = 64 * 1024;

/// A run, as the table holds it and its readers see it. Cheap to share; the process tree is
/// owned by the run's own task, which ends it when the program exits, on [`Run::stop`], and
/// when the runtime shuts down with the server.
pub struct Run {
    shared: Arc<Shared>,
}

struct Shared {
    /// The folder it started in, canonical as [`crate::resolve_cwd`] gave it.
    cwd: PathBuf,
    ring: Mutex<LogRing>,
    info: watch::Sender<RunInfo>,
    stop: watch::Sender<bool>,
    clock: Arc<dyn Clock>,
}

/// What [`start`] starts: everything checked and resolved.
pub(crate) struct Prepared {
    pub(crate) id: ScriptRunId,
    pub(crate) script: String,
    pub(crate) owner: Owner,
    pub(crate) program: PathBuf,
    pub(crate) args: Vec<String>,
    pub(crate) cwd: PathBuf,
    pub(crate) env: Vec<(OsString, OsString)>,
    pub(crate) ring_bytes: usize,
}

/// Starts the tree and its tasks, on the current tokio runtime. The log's first line is the
/// command line as it is run.
pub(crate) fn start(p: Prepared, clock: Arc<dyn Clock>) -> Result<Run, RunError> {
    let mut spec = Spec::new(&p.program)
        .args(&p.args)
        .env_clear()
        .cwd(&p.cwd)
        .stdin(Io::Null)
        .stdout(Io::Piped)
        .stderr(Io::Piped)
        .require_plain_batch_args();
    for (name, value) in &p.env {
        spec = spec.env(name, value);
    }
    let mut child = papote_process::spawn(&spec)?;
    let (stdout, stderr) = (child.take_stdout(), child.take_stderr());
    let info = RunInfo {
        id: p.id,
        script: p.script,
        owner: p.owner,
        state: RunState::Running,
        pid: child.id(),
        started_at: clock.now(),
        ended_at: None,
        exit_code: None,
        log_bytes: 0,
        dropped: 0,
        stopped_by: None,
    };
    let shared = Arc::new(Shared {
        cwd: p.cwd.clone(),
        ring: Mutex::new(LogRing::new(p.ring_bytes)),
        info: watch::channel(info).0,
        stop: watch::channel(false).0,
        clock,
    });
    let line = crate::place::shown_command(&p.program, &p.args);
    shared.push(
        Stream::System,
        format!("{line}  (in {})\n", p.cwd.display()),
    );
    let readers = [
        stdout.map(|o| tokio::spawn(read_pipe(o, Stream::Stdout, Arc::clone(&shared)))),
        stderr.map(|e| tokio::spawn(read_pipe(e, Stream::Stderr, Arc::clone(&shared)))),
    ];
    tokio::spawn(supervise(child, readers, Arc::clone(&shared)));
    Ok(Run { shared })
}

#[cfg(test)]
mod tests;

impl Shared {
    fn ring(&self) -> MutexGuard<'_, LogRing> {
        self.ring.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Appends text to the log and brings the record's sizes up to date.
    fn push(&self, stream: Stream, text: String) {
        let mut ring = self.ring();
        ring.push(Chunk {
            stream,
            ts: self.clock.now(),
            text,
        });
        let (end, dropped) = (ring.end(), ring.dropped());
        self.info.send_modify(|i| {
            i.log_bytes = end;
            i.dropped = dropped;
        });
    }
}

/// Reads one pipe to its end into the ring. A read error ends it as the end of the pipe does.
async fn read_pipe(mut pipe: impl AsyncRead + Unpin, stream: Stream, shared: Arc<Shared>) {
    let mut buf = vec![0; READ_BYTES];
    let mut text = Utf8Pieces::default();
    loop {
        match pipe.read(&mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(n) => shared.push(stream, text.push(&buf[..n])),
        }
    }
    shared.push(stream, text.finish());
}

/// Waits for the first process to exit, or for a stop and then the end of the tree; lets the
/// pipes drain; ends what is left of the tree; and writes the final state and the log's last
/// line, under the ring's lock, so a reader that sees the run ended also reads that line.
async fn supervise(
    mut child: Supervised,
    readers: [Option<JoinHandle<()>>; 2],
    shared: Arc<Shared>,
) {
    let _end = EndOnDrop(Arc::clone(&shared));
    let mut stop = shared.stop.subscribe();
    let asked = async {
        // The sender lives in `shared`, held here: the wait ends only with a stop.
        stop.wait_for(|asked| *asked).await.is_ok()
    };
    let status = tokio::select! {
        status = child.wait() => status,
        true = asked => {
            // A failed stop leaves the kill on drop, below, to end the tree.
            let _ = child.stop(STOP_GRACE).await;
            child.wait().await
        }
    };
    let outcome = match status {
        Ok(status) => Outcome::Exit(status.code()),
        Err(error) => Outcome::WaitFailed(error.to_string()),
    };
    let mut readers: Vec<JoinHandle<()>> = readers.into_iter().flatten().collect();
    if !drained(&mut readers).await {
        // Something the program started still holds a pipe: the tree goes, then the pipes close.
        let _ = child.kill().await;
        if !drained(&mut readers).await {
            readers.iter().for_each(JoinHandle::abort);
        }
    }
    // The tree ends with the run, whatever it left behind (a kill on drop, the Job on Windows).
    drop(child);
    shared.finish(&outcome);
}

/// How a run ended, for its record and the log's last line.
enum Outcome {
    /// The first process exited, with this code (`None`: ended by a signal).
    Exit(Option<i32>),
    /// Waiting for the process failed: its end is unknown.
    WaitFailed(String),
    /// The task supervising the run ended before it could say (it panicked, or the runtime
    /// shut down).
    Lost,
}

/// Ends the run's record when the supervising task goes away without having done it, so
/// [`Run::ended`] never waits for a task that is no more.
struct EndOnDrop(Arc<Shared>);

impl Drop for EndOnDrop {
    fn drop(&mut self) {
        self.0.finish(&Outcome::Lost);
    }
}

impl Shared {
    /// Writes the final state and the log's last line, once: a run already ended is left as
    /// it is.
    fn finish(&self, outcome: &Outcome) {
        let mut ring = self.ring();
        if !self.info.borrow().state.is_live() {
            return;
        }
        let code = match outcome {
            Outcome::Exit(code) => *code,
            Outcome::WaitFailed(_) | Outcome::Lost => None,
        };
        let ended_at = self.clock.now();
        let mut last = String::new();
        self.info.send_modify(|i| {
            i.state = i.state.on_exit(code);
            i.exit_code = code;
            i.ended_at = Some(ended_at);
            last = last_line(i.state, outcome);
        });
        ring.push(Chunk {
            stream: Stream::System,
            ts: ended_at,
            text: last,
        });
        let (end, dropped) = (ring.end(), ring.dropped());
        self.info.send_modify(|i| {
            i.log_bytes = end;
            i.dropped = dropped;
        });
    }
}

/// Whether both readers ended within [`EXIT_DRAIN`].
async fn drained(readers: &mut [JoinHandle<()>]) -> bool {
    let all = async {
        for reader in readers.iter_mut() {
            let _ = reader.await;
        }
    };
    tokio::time::timeout(EXIT_DRAIN, all).await.is_ok()
}

/// The log's last line, a sentence the person reads in the Runner's log: how the run ended.
/// A failed exit keeps its code ("The script failed with exit code 3."), which agents read in
/// the log; a stopped run says only that it was stopped, whatever the program then did, as its
/// state says. `state` is the final one [`RunState::on_exit`] gave.
fn last_line(state: RunState, outcome: &Outcome) -> String {
    let sentence = match (state, outcome) {
        (RunState::Stopped, _) => "The script was stopped.".to_owned(),
        (_, Outcome::Exit(Some(0))) => "The script finished.".to_owned(),
        (_, Outcome::Exit(Some(code))) => format!("The script failed with exit code {code}."),
        (_, Outcome::Exit(None)) => "The script failed: the system ended it.".to_owned(),
        (_, Outcome::WaitFailed(why)) => {
            let why = why.trim();
            let end = if why.ends_with(['.', '!', '?']) {
                ""
            } else {
                "."
            };
            format!("The script's end could not be read: {why}{end}")
        }
        (_, Outcome::Lost) => "Papote lost track of the script before it ended.".to_owned(),
    };
    sentence + "\n"
}

impl Run {
    /// Its record as it is now.
    pub fn info(&self) -> RunInfo {
        self.shared.info.borrow().clone()
    }

    /// Its id.
    pub fn id(&self) -> ScriptRunId {
        self.shared.info.borrow().id.clone()
    }

    /// Its record as it changes: each output read, the stop, the end. Ends with the run's
    /// last value once nothing holds the run.
    pub fn watch(&self) -> watch::Receiver<RunInfo> {
        self.shared.info.subscribe()
    }

    /// The log from `cursor` (0 for its start), at most about `max_bytes`: give the returned
    /// cursor to the next read. Readable after the run ended, as long as the table keeps it.
    pub fn read(&self, cursor: u64, max_bytes: usize) -> LogRead {
        self.shared.ring().read(cursor, max_bytes)
    }

    /// Waits until the run has reached a final state, and its log's last line is in, and
    /// returns its record.
    pub async fn ended(&self) -> RunInfo {
        let mut rx = self.shared.info.subscribe();
        // The sender lives in `shared`, which `self` holds, so the wait cannot fail; and the
        // supervising task ends the record even when it is lost ([`EndOnDrop`]).
        let _ = rx.wait_for(|i| !i.state.is_live()).await;
        rx.borrow().clone()
    }

    /// Stops the run: `stopping` at once, then the whole tree ended (at once on Windows,
    /// `SIGTERM` then a kill after [`STOP_GRACE`] on Unix), and `stopped`. Returns the final
    /// record; a run already ended is returned as it is.
    pub async fn stop(&self) -> RunInfo {
        self.ask_stop(None);
        self.ended().await
    }

    /// The folder it started in: canonical, as [`crate::resolve_cwd`] gave it.
    pub fn cwd(&self) -> &std::path::Path {
        &self.shared.cwd
    }

    /// Asks the stop of [`Run::stop`] without waiting for the end; a running run's record then
    /// carries `by`. A run already stopping or ended is left as it is, its record unchanged.
    pub(crate) fn ask_stop(&self, by: Option<StoppedBy>) {
        let mut asked = false;
        self.shared.info.send_if_modified(|i| {
            let next = i.state.on_stop();
            asked = next != i.state;
            if asked {
                i.state = next;
                i.stopped_by = by;
            }
            asked
        });
        if asked {
            self.shared.stop.send_replace(true);
        }
    }
}
