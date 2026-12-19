//! One plugin process and the JSON-RPC 2.0 channel on its stdio: one JSON message per line.
//!
//! Four tasks per process: a writer (stdin), a reader (stdout: responses go to the waiting
//! call, notifications to the host), a stderr reader (kept with a cap, see [`StderrTail`]) and
//! a supervisor that owns the process, waits for its exit and kills its tree when asked or
//! when the [`Client`] is dropped. The reader is in [`crate::client_read`].

use crate::callers::{Caller, Callers};
use crate::client_progress::{Expired, ProgressWait, Progresses};
use crate::client_read::read_stdout;
use crate::host::lock;
use crate::requests::Requests;
use crate::stderr::StderrTail;
use papote_core::plugin::PluginError;
use papote_core::process_owners::Registration;
use papote_process::{Io, Spec, Supervised};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::{mpsc, oneshot, watch};

/// Largest message line read from a plugin; a longer one fails the plugin. The runner reads
/// the same constant and refuses a component's line past it before it reaches the host.
pub const MAX_LINE: usize = papote_core::plugin::mcp::MAX_LINE;

/// MCP's notification that the core no longer waits for a request.
pub const CANCELLED: &str = "notifications/cancelled";

/// What the process sends the host besides responses.
#[derive(Debug)]
pub enum Event {
    /// A notification (`status.changed`, …).
    Notification {
        /// Its method.
        method: String,
        /// Its params (`{}` when absent).
        params: Value,
    },
    /// The process ended on its own (not killed by the host): why, for the person.
    Exited(String),
}

/// The calls waiting for their response, by message id.
pub(crate) type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, PluginError>>>>>;

/// A running plugin process. Dropping it kills the process tree.
pub struct Client {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
    /// The calls sent with [`Client::call_with_progress`], by token, while they are waited for.
    progresses: Progresses,
    /// Who each message sent with [`Client::call_for`] is for, while it is waited for.
    callers: Callers,
    next: AtomicU64,
    kill: Mutex<Option<oneshot::Sender<()>>>,
    /// Turns `true` once its supervisor is done: the process tree is gone.
    gone: watch::Receiver<bool>,
    /// The end of its stderr.
    pub stderr: Arc<StderrTail>,
    label: String,
}

impl Client {
    /// Starts `spec` (its three streams are piped here). `first`, when given, is written as
    /// the first line on its stdin, before any message (the runner's start configuration).
    /// `label` names the plugin in logs. Events go to `events` until the process ends.
    /// `requests` answers the process's own requests to the core (a runner's); without it
    /// each is answered `-32601`. `callers` is the table `requests` reads to learn whom a
    /// message it serves is for ([`crate::callers`]). `owned` registers its pid in the process
    /// owners; the row is kept until its tree is gone.
    pub fn start(
        spec: Spec,
        first: Option<String>,
        label: String,
        events: mpsc::UnboundedSender<Event>,
        requests: Option<Requests>,
        callers: Callers,
        owned: impl FnOnce(Option<u32>) -> Registration,
    ) -> Result<Arc<Client>, PluginError> {
        let spec = spec.stdin(Io::Piped).stdout(Io::Piped).stderr(Io::Piped);
        let mut child =
            papote_process::spawn(&spec).map_err(|e| PluginError::Unavailable(e.to_string()))?;
        let registration = owned(child.id());
        let (Some(stdin), Some(stdout), Some(stderr)) =
            (child.take_stdin(), child.take_stdout(), child.take_stderr())
        else {
            return Err(PluginError::Unavailable(
                "its pipes could not be opened".into(),
            ));
        };
        let (out, mut lines) = mpsc::unbounded_channel::<String>();
        if let Some(first) = first {
            // Queued before anything else can be sent: it is the first line written.
            let _ = out.send(first);
        }
        let pending: Pending = Arc::default();
        let progresses: Progresses = Arc::default();
        let tail = Arc::new(StderrTail::new(label.clone()));
        let (kill, killed) = oneshot::channel();

        tokio::spawn(async move {
            let mut stdin = stdin;
            while let Some(line) = lines.recv().await {
                let ok = stdin.write_all(line.as_bytes()).await.is_ok()
                    && stdin.write_all(b"\n").await.is_ok()
                    && stdin.flush().await.is_ok();
                if !ok {
                    break;
                }
            }
            // Dropping stdin closes it: a plugin exits when its input ends.
        });
        let reader = tokio::spawn(read_stdout(
            BufReader::new(stdout),
            pending.clone(),
            progresses.clone(),
            out.clone(),
            events.clone(),
            requests,
        ));
        let tail2 = tail.clone();
        let stderr = tokio::spawn(async move { tail2.read_from(stderr).await });
        let (gone_tx, gone) = watch::channel(false);
        let outputs = Outputs { reader, stderr };
        let supervised = supervise(
            child,
            killed,
            outputs,
            pending.clone(),
            tail.clone(),
            events,
        );
        tokio::spawn(async move {
            supervised.await;
            drop(registration);
            // Nobody may be watching: a client dropped without a stop.
            let _ = gone_tx.send(true);
        });
        Ok(Arc::new(Client {
            out,
            pending,
            progresses,
            callers,
            next: AtomicU64::new(1),
            kill: Mutex::new(Some(kill)),
            gone,
            stderr: tail,
            label,
        }))
    }

    /// Sends a request and waits for its response at most `timeout`.
    pub async fn call(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Result<Value, PluginError> {
        self.request(method, params, timeout, None, None, None)
            .await
    }

    /// As [`Client::call`], for a request the plugin should drop when the core stops waiting:
    /// if this future is dropped before the answer, or the call times out, the plugin gets
    /// MCP's `notifications/cancelled` `{ requestId, reason }` (best effort; the process runs
    /// on). `reason` is the one sent on a drop.
    pub async fn call_cancellable(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        reason: &str,
    ) -> Result<Value, PluginError> {
        self.request(method, params, timeout, Some(reason), None, None)
            .await
    }

    /// As [`Client::call`], or [`Client::call_cancellable`] with `cancel`, for a message sent
    /// for `caller`: what the process asks while serving it may act for that caller.
    pub async fn call_for(
        &self,
        caller: Caller,
        method: &str,
        params: Value,
        timeout: Duration,
        cancel: Option<&str>,
    ) -> Result<Value, PluginError> {
        self.request(method, params, timeout, cancel, Some(caller), None)
            .await
    }

    /// A handler call that may report progress ([`crate::client_progress`]), for `caller` when
    /// it has one, never cancelled: `params._meta.progressToken` is the message's id, and the
    /// call times out after `wait.window` without an answer or a report, or after `wait.cap`.
    pub(crate) async fn call_with_progress(
        &self,
        caller: Option<Caller>,
        method: &str,
        params: Value,
        wait: ProgressWait,
    ) -> Result<Value, PluginError> {
        self.request(method, params, wait.window, None, caller, Some(wait))
            .await
    }

    async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        cancel: Option<&str>,
        caller: Option<Caller>,
        progress: Option<ProgressWait>,
    ) -> Result<Value, PluginError> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        // Before the message is sent, so a request the process makes serving it finds it.
        let _caller = caller.map(|caller| self.callers.enter(id, caller));
        // Before it is sent too, so its first report is not taken for an unknown token's.
        let reports = progress
            .as_ref()
            .map(|_| crate::client_progress::register(&self.progresses, id));
        let params = match progress {
            Some(_) => crate::client_progress::with_token(params, id),
            None => params,
        };
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id, tx);
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if self.out.send(line.to_string()).is_err() {
            lock(&self.pending).remove(&id);
            return Err(PluginError::Unavailable(format!(
                "{} has exited",
                self.label
            )));
        }
        let mut waiting = Waiting {
            client: self,
            id,
            cancel: cancel.map(str::to_owned),
            done: false,
        };
        let mut rx = rx;
        let answer = match (&progress, reports) {
            (Some(wait), Some((_registered, mut reports))) => {
                crate::client_progress::answered_with_progress(
                    &self.callers,
                    id,
                    &mut rx,
                    &mut reports,
                    wait,
                )
                .await
            }
            _ => answered_within(&self.callers, id, timeout, &mut rx)
                .await
                .ok_or(Expired::Silent),
        };
        match answer {
            Ok(Ok(answer)) => {
                waiting.answered();
                answer
            }
            Ok(Err(_)) => {
                waiting.answered();
                Err(PluginError::Unavailable(format!(
                    "{} has exited",
                    self.label
                )))
            }
            Err(expired) => {
                if waiting.cancel.is_some() {
                    waiting.cancel = Some(format!("no answer within {} s", timeout.as_secs()));
                }
                drop(waiting);
                Err(PluginError::Timeout(timed_out(
                    method,
                    timeout,
                    progress.as_ref(),
                    expired,
                )))
            }
        }
    }

    /// Sends a notification (no answer).
    pub fn notify(&self, method: &str, params: Value) {
        let line = json!({ "jsonrpc": "2.0", "method": method, "params": params });
        // A closed channel means the process is gone; its exit is reported elsewhere.
        let _ = self.out.send(line.to_string());
    }

    /// Turns `true` once the process tree is gone; errs once its supervisor's task is gone too.
    pub(crate) fn gone(&self) -> watch::Receiver<bool> {
        self.gone.clone()
    }

    /// Kills the process tree now.
    pub fn kill(&self) {
        if let Some(kill) = lock(&self.kill).take() {
            let _ = kill.send(());
        }
    }

    /// Stops the process tree as [`Client::kill`] does (on Unix the process is given its
    /// grace to end on its own first) and waits until it is gone, or had ended already.
    pub async fn stop(&self) {
        self.kill();
        let mut gone = self.gone.clone();
        // An error: the supervisor's task is gone, and the process with it.
        let _ = gone.wait_for(|gone| *gone).await;
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        self.kill();
    }
}

/// The timeout's words: a call without progress got no answer within `timeout`; one with
/// progress had no answer nor report within it, or ran into its cap.
fn timed_out(
    method: &str,
    timeout: Duration,
    progress: Option<&ProgressWait>,
    expired: Expired,
) -> String {
    match (progress, expired) {
        (None, _) => format!("{method} got no answer within {} s", timeout.as_secs()),
        (Some(wait), Expired::Silent) => format!(
            "{method} got no answer nor progress within {} s",
            wait.window.as_secs()
        ),
        (Some(wait), Expired::Capped) => format!(
            "{method} got no answer within {} s, the most a call reporting progress may run",
            wait.cap.as_secs()
        ),
    }
}

/// Waits for `rx` until `timeout` of time **not held** has passed: while the process waits for
/// the person to answer a question it asked serving message `id` ([`Callers::hold`]), the
/// clock does not run. `None` when it ran out.
pub(crate) async fn answered_within<T>(
    callers: &Callers,
    id: u64,
    timeout: Duration,
    rx: &mut oneshot::Receiver<T>,
) -> Option<Result<T, oneshot::error::RecvError>> {
    let mut spent = Duration::ZERO;
    loop {
        // Made before the hold is read, so a hold that begins or ends in between wakes it.
        let changed = callers.changed();
        tokio::pin!(changed);
        if callers.is_held(id) {
            tokio::select! {
                answer = &mut *rx => return Some(answer),
                () = &mut changed => continue,
            }
        }
        let started = tokio::time::Instant::now();
        tokio::select! {
            answer = &mut *rx => return Some(answer),
            () = tokio::time::sleep(timeout.saturating_sub(spent)) => return None,
            () = &mut changed => spent += started.elapsed(),
        }
    }
}

/// How long a process the host stops may take to end on its own before its tree is killed
/// ([`Supervised::stop`]; Unix only, Windows kills at once). Longer than the runner's own
/// wait for its programs, so it ends them before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(5);

/// The tasks reading a process's output, which its supervisor waits on after the exit.
struct Outputs {
    /// Reads stdout; ends with a fault to stop the process for, or `None` at its end.
    reader: tokio::task::JoinHandle<Option<String>>,
    /// Reads stderr into the tail; ends at the end of the pipe.
    stderr: tokio::task::JoinHandle<()>,
}

async fn supervise(
    mut child: Supervised,
    mut killed: oneshot::Receiver<()>,
    outputs: Outputs,
    pending: Pending,
    tail: Arc<StderrTail>,
    events: mpsc::UnboundedSender<Event>,
) {
    let Outputs { reader, stderr } = outputs;
    let mut reader = Some(reader);
    let why = loop {
        tokio::select! {
            status = child.wait() => break exit_text(status),
            fault = async { reader.as_mut()?.await.ok() }, if reader.is_some() => {
                reader = None;
                if let Some(Some(fault)) = fault {
                    let _ = child.stop(STOP_GRACE).await;
                    break format!("was stopped: it {fault}");
                }
                // Output closed: the exit follows; the loop waits for it (or for a kill).
            }
            _ = &mut killed => {
                // The reader owns the requests under way: they end with the process.
                if let Some(reader) = &reader {
                    reader.abort();
                }
                fail_all(&pending, "was stopped");
                let _ = child.stop(STOP_GRACE).await;
                return;
            }
        }
    };
    // Let the reader hand over the responses written before the exit.
    // One that does not end by then is aborted, with the requests it still answers.
    if let Some(mut reader) = reader
        && tokio::time::timeout(Duration::from_secs(1), &mut reader)
            .await
            .is_err()
    {
        reader.abort();
    }
    let _ = child.kill().await;
    // Its last words may still sit in the pipe when the exit is seen: the failure quotes the
    // tail once the reader has reached the pipe's end, which comes as soon as the rest is read
    // since the tree is gone. A handle held open outside the tree cannot hold the failure up
    // past the bound; the reader then runs on, detached.
    let _ = tokio::time::timeout(Duration::from_secs(1), stderr).await;
    let stderr = tail.last_lines(5);
    let message = if stderr.is_empty() {
        format!("the process {why}")
    } else {
        format!("the process {why}; stderr ends with:\n{stderr}")
    };
    fail_all(&pending, &message);
    let _ = events.send(Event::Exited(message));
}

fn exit_text(status: Result<std::process::ExitStatus, papote_process::ProcessError>) -> String {
    match status {
        Ok(s) => format!("exited ({s})"),
        Err(e) => format!("could not be watched: {e}"),
    }
}

fn fail_all(pending: &Pending, why: &str) {
    for (_, tx) in lock(pending).drain() {
        let _ = tx.send(Err(PluginError::Unavailable(why.to_owned())));
    }
}

/// A request sent and not yet answered. Dropped unanswered (the caller stopped waiting, or
/// the call timed out), it forgets the request and, for a cancellable one, tells the plugin.
struct Waiting<'a> {
    client: &'a Client,
    id: u64,
    /// The reason to send with `notifications/cancelled`; `None`: send nothing.
    cancel: Option<String>,
    /// The answer came, or the process ended: nothing to forget or cancel.
    done: bool,
}

impl Waiting<'_> {
    /// The answer came (or the process ended): nothing to cancel.
    fn answered(&mut self) {
        self.done = true;
    }
}

impl Drop for Waiting<'_> {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let pending = lock(&self.client.pending).remove(&self.id);
        if let (Some(_), Some(reason)) = (pending, self.cancel.take()) {
            self.client
                .notify(CANCELLED, json!({ "requestId": self.id, "reason": reason }));
        }
    }
}
