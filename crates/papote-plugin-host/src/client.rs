//! One plugin process and the JSON-RPC 2.0 channel on its stdio: one JSON message per line.
//!
//! Four tasks per process: a writer (stdin), a reader (stdout: responses go to the waiting
//! call, notifications to the host), a stderr reader (kept with a cap, see [`StderrTail`]) and
//! a supervisor that owns the process, waits for its exit and kills its tree when asked or
//! when the [`Client`] is dropped.

use crate::callers::{Caller, Callers};
use crate::requests::Requests;
use crate::stderr::StderrTail;
use papote_core::plugin::PluginError;
use papote_process::{Io, Spec, Supervised};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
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

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, PluginError>>>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// A running plugin process. Dropping it kills the process tree.
pub struct Client {
    out: mpsc::UnboundedSender<String>,
    pending: Pending,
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
    /// message it serves is for ([`crate::callers`]).
    pub fn start(
        spec: Spec,
        first: Option<String>,
        label: String,
        events: mpsc::UnboundedSender<Event>,
        requests: Option<Requests>,
        callers: Callers,
    ) -> Result<Arc<Client>, PluginError> {
        let spec = spec.stdin(Io::Piped).stdout(Io::Piped).stderr(Io::Piped);
        let mut child =
            papote_process::spawn(&spec).map_err(|e| PluginError::Unavailable(e.to_string()))?;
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
            out.clone(),
            events.clone(),
            requests,
        ));
        let tail2 = tail.clone();
        tokio::spawn(async move { tail2.read_from(stderr).await });
        let (gone_tx, gone) = watch::channel(false);
        let supervised = supervise(child, killed, reader, pending.clone(), tail.clone(), events);
        tokio::spawn(async move {
            supervised.await;
            // Nobody may be watching: a client dropped without a stop.
            let _ = gone_tx.send(true);
        });
        Ok(Arc::new(Client {
            out,
            pending,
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
        self.request(method, params, timeout, None, None).await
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
        self.request(method, params, timeout, Some(reason), None)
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
        self.request(method, params, timeout, cancel, Some(caller))
            .await
    }

    async fn request(
        &self,
        method: &str,
        params: Value,
        timeout: Duration,
        cancel: Option<&str>,
        caller: Option<Caller>,
    ) -> Result<Value, PluginError> {
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        // Before the message is sent, so a request the process makes serving it finds it.
        let _caller = caller.map(|caller| self.callers.enter(id, caller));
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
        let answer = tokio::time::timeout(timeout, rx).await;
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
            Err(_) => {
                if waiting.cancel.is_some() {
                    waiting.cancel = Some(format!("no answer within {} s", timeout.as_secs()));
                }
                drop(waiting);
                Err(PluginError::Timeout(format!(
                    "{method} got no answer within {} s",
                    timeout.as_secs()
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

/// Reads one line of at most `MAX_LINE` bytes. `Ok(None)` at the end; an error for a longer line.
async fn read_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<()>> {
    buf.clear();
    let n = (&mut *reader)
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', buf)
        .await?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() != Some(&b'\n') && buf.len() > MAX_LINE {
        return Err(std::io::Error::other(format!(
            "a message over {MAX_LINE} bytes"
        )));
    }
    Ok(Some(()))
}

/// Dispatches stdout until it ends. Returns why reading stopped, if it was a fault.
async fn read_stdout<R: AsyncBufRead + Unpin>(
    mut reader: R,
    pending: Pending,
    out: mpsc::UnboundedSender<String>,
    events: mpsc::UnboundedSender<Event>,
    requests: Option<Requests>,
) -> Option<String> {
    let mut buf = Vec::new();
    loop {
        match read_line(&mut reader, &mut buf).await {
            Ok(None) => return None,
            Err(e) => return Some(e.to_string()),
            Ok(Some(())) => {}
        }
        let text = String::from_utf8_lossy(&buf);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(text) else {
            return Some(format!("wrote a line that is not JSON: {text:.120}"));
        };
        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id").filter(|v| !v.is_null());
        match (method, id) {
            (None, Some(id)) => {
                let waiting = id.as_u64().and_then(|n| lock(&pending).remove(&n));
                if let Some(tx) = waiting {
                    let _ = tx.send(response(&msg));
                }
            }
            (Some(method), None) => {
                let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
                let _ = events.send(Event::Notification {
                    method: method.to_owned(),
                    params,
                });
            }
            (Some(method), Some(id)) => {
                // Answered by `crate::requests` (settings for every plugin, secrets for a
                // runner); without it, by none.
                let Some(requests) = &requests else {
                    let reply = json!({ "jsonrpc": "2.0", "id": id, "error": {
                        "code": -32601, "message": format!("the core answers no {method:?}") } });
                    let _ = out.send(reply.to_string());
                    continue;
                };
                let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
                let (answering, out, id) =
                    (requests(method.to_owned(), params), out.clone(), id.clone());
                // In a task: the answer may wait on the secret store, and stdout must go on.
                tokio::spawn(async move {
                    let reply = match answering.await {
                        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                        Err((code, message)) => json!({ "jsonrpc": "2.0", "id": id,
                            "error": { "code": code, "message": message } }),
                    };
                    let _ = out.send(reply.to_string());
                });
            }
            (None, None) => {}
        }
    }
}

fn response(msg: &Value) -> Result<Value, PluginError> {
    if let Some(err) = msg.get("error") {
        return Err(PluginError::Remote {
            code: err.get("code").and_then(Value::as_i64).unwrap_or(0),
            message: err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("no message")
                .to_owned(),
            data: err.get("data").cloned(),
        });
    }
    msg.get("result")
        .cloned()
        .ok_or_else(|| PluginError::Protocol("a response with neither result nor error".into()))
}

/// How long a process the host stops may take to end on its own before its tree is killed
/// ([`Supervised::stop`]; Unix only, Windows kills at once). Longer than the runner's own
/// wait for its programs, so it ends them before it is killed.
const STOP_GRACE: Duration = Duration::from_secs(5);

async fn supervise(
    mut child: Supervised,
    mut killed: oneshot::Receiver<()>,
    reader: tokio::task::JoinHandle<Option<String>>,
    pending: Pending,
    tail: Arc<StderrTail>,
    events: mpsc::UnboundedSender<Event>,
) {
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
                fail_all(&pending, "was stopped");
                let _ = child.stop(STOP_GRACE).await;
                return;
            }
        }
    };
    // Let the reader hand over the responses written before the exit.
    if let Some(reader) = reader {
        let _ = tokio::time::timeout(Duration::from_secs(1), reader).await;
    }
    let _ = child.kill().await;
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
