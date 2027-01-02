//! The CDP client over one engine's pipe ([`CdpPipe`]): numbers the commands, routes each
//! answer to its caller by `id` and each event to its page by `sessionId`.
//!
//! Pages are attached with **flattened sessions** (`Target.attachToTarget` with `flatten:
//! true`): a page's commands carry its `sessionId` on the one channel, and its events come back
//! with it, so one reader serves every page.

use crate::CdpPipe;
use crate::disguise::Disguise;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinHandle;

/// How long one command may wait for its answer unless the caller says otherwise.
pub(crate) const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// Why a command got no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CdpError {
    /// The channel ended: the browser exited or was stopped.
    #[error("the browser has stopped")]
    Closed,
    /// No answer in time.
    #[error("the browser did not answer {method} within {seconds} s")]
    Timeout {
        /// The command.
        method: String,
        /// The time it was given.
        seconds: u64,
    },
    /// The browser answered with an error.
    #[error("{method}: {message}")]
    Protocol {
        /// The command.
        method: String,
        /// The browser's message.
        message: String,
    },
}

/// An event of one page's session: its CDP method and params.
#[derive(Debug, Clone)]
pub(crate) struct Event {
    pub method: String,
    pub params: Value,
}

type Answer = Result<Value, CdpError>;

#[derive(Debug, Default)]
struct Shared {
    pending: Mutex<HashMap<u64, oneshot::Sender<Answer>>>,
    sessions: Mutex<HashMap<String, mpsc::UnboundedSender<Event>>>,
    /// Where the browser's own events go (those of no session), once someone listens.
    browser: Mutex<Option<mpsc::UnboundedSender<Event>>>,
    closed: AtomicBool,
}

/// Aborts the reader when the last clone of the client goes.
#[derive(Debug)]
struct Reader(JoinHandle<()>);

impl Drop for Reader {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// One engine's client. Cheap to clone; every clone is the same client.
#[derive(Debug, Clone)]
pub(crate) struct CdpClient {
    pipe: CdpPipe,
    next_id: Arc<AtomicU64>,
    shared: Arc<Shared>,
    /// The user agent each page of the engine is given, when it has one ([`crate::disguise`]).
    disguise: Option<Arc<Disguise>>,
    _reader: Arc<Reader>,
}

impl CdpClient {
    /// A client over `pipe`, which nobody else reads from.
    pub(crate) fn new(pipe: CdpPipe) -> Self {
        let shared = Arc::new(Shared::default());
        let reader = tokio::spawn(read(pipe.clone(), shared.clone()));
        Self {
            pipe,
            // The engine's start used id 0.
            next_id: Arc::new(AtomicU64::new(1)),
            shared,
            disguise: None,
            _reader: Arc::new(Reader(reader)),
        }
    }

    /// The same client, whose pages are given `disguise` as they are attached.
    pub(crate) fn with_disguise(mut self, disguise: Option<Arc<Disguise>>) -> Self {
        self.disguise = disguise;
        self
    }

    /// The user agent each page of the engine is given, if any.
    pub(crate) fn disguise(&self) -> Option<&Arc<Disguise>> {
        self.disguise.as_ref()
    }

    /// Whether the channel has ended.
    pub(crate) fn is_closed(&self) -> bool {
        self.shared.closed.load(Ordering::SeqCst)
    }

    /// Whether `other` is this same client.
    pub(crate) fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    /// Sends `method` with `params` to the browser, or to the page of `session`, and waits up
    /// to `timeout` for its result: the send included, so a writer the browser stopped reading
    /// (a full queue) never holds the caller past it.
    pub(crate) async fn call(
        &self,
        session: Option<&str>,
        method: &str,
        params: Value,
        timeout: Duration,
    ) -> Answer {
        if self.is_closed() {
            return Err(CdpError::Closed);
        }
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        lock(&self.shared.pending).insert(id, tx);
        let mut command = json!({ "id": id, "method": method, "params": params });
        if let Some(session) = session {
            command["sessionId"] = json!(session);
        }
        let exchange = async {
            if self.pipe.send(command.to_string()).await.is_err() {
                return Err(CdpError::Closed);
            }
            match rx.await {
                Ok(answer) => answer.map_err(|e| named(method, e)),
                Err(_) => Err(CdpError::Closed),
            }
        };
        let answer = match tokio::time::timeout(timeout, exchange).await {
            Ok(answer) => answer,
            Err(_) => Err(CdpError::Timeout {
                method: method.to_owned(),
                seconds: timeout.as_secs(),
            }),
        };
        if answer.is_err() {
            lock(&self.shared.pending).remove(&id);
        }
        answer
    }

    /// The events of `session` from now on. The stream ends when the session is detached
    /// (the page closed or crashed) or the channel ends.
    pub(crate) fn events(&self, session: &str) -> mpsc::UnboundedReceiver<Event> {
        let (tx, rx) = mpsc::unbounded_channel();
        if !self.is_closed() {
            lock(&self.shared.sessions).insert(session.to_owned(), tx);
        }
        rx
    }

    /// The browser's own events (of no session: `Target.targetCreated`, …) from now on; a
    /// second call takes them from the first. The stream ends with the channel.
    pub(crate) fn browser_events(&self) -> mpsc::UnboundedReceiver<Event> {
        let (tx, rx) = mpsc::unbounded_channel();
        if !self.is_closed() {
            *lock(&self.shared.browser) = Some(tx);
        }
        rx
    }

    /// Puts `event` in `session`'s stream behind every event the browser sent before it: the
    /// reader hands events on in the channel's order, one message at a time, so an event sent
    /// before the answer to a call already awaited is in the stream ahead of it. `false` when
    /// the session is not attached.
    pub(crate) fn inject(&self, session: &str, event: Event) -> bool {
        lock(&self.shared.sessions)
            .get(session)
            .is_some_and(|tx| tx.send(event).is_ok())
    }

    /// Whether `session` is still attached.
    pub(crate) fn attached(&self, session: &str) -> bool {
        !self.is_closed() && lock(&self.shared.sessions).contains_key(session)
    }
}

/// Reads every message of the channel until it ends, then fails what still waits.
async fn read(pipe: CdpPipe, shared: Arc<Shared>) {
    while let Some(text) = pipe.recv().await {
        let Ok(message) = serde_json::from_str::<Value>(&text) else {
            continue;
        };
        route(&shared, message);
    }
    shared.closed.store(true, Ordering::SeqCst);
    lock(&shared.sessions).clear();
    lock(&shared.browser).take();
    for (_, waiting) in lock(&shared.pending).drain() {
        let _ = waiting.send(Err(CdpError::Closed));
    }
}

/// Hands an answer to its caller, an event to its session.
fn route(shared: &Shared, mut message: Value) {
    if let Some(id) = message.get("id").and_then(Value::as_u64) {
        let Some(waiting) = lock(&shared.pending).remove(&id) else {
            return; // its caller gave up waiting
        };
        let answer = match message.get_mut("error") {
            Some(error) => Err(CdpError::Protocol {
                method: String::new(),
                message: error
                    .get("message")
                    .and_then(Value::as_str)
                    .unwrap_or("unknown error")
                    .to_owned(),
            }),
            None => Ok(message
                .get_mut("result")
                .map(Value::take)
                .unwrap_or(Value::Null)),
        };
        let _ = waiting.send(answer);
        return;
    }
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        return;
    };
    let method = method.to_owned();
    let params = message
        .get_mut("params")
        .map(Value::take)
        .unwrap_or(Value::Null);
    // A session detached: its events end, so whoever listens to it (a page, a child's guard)
    // is done. A page's own detach comes on the browser's session; a frame's or a worker's
    // (flattened, auto-attached) on its parent's.
    if method == "Target.detachedFromTarget"
        && let Some(detached) = params.get("sessionId").and_then(Value::as_str)
    {
        lock(&shared.sessions).remove(detached);
    }
    match message.get("sessionId").and_then(Value::as_str) {
        Some(session) => {
            let mut sessions = lock(&shared.sessions);
            let gone = sessions
                .get(session)
                .is_some_and(|tx| tx.send(Event { method, params }).is_err());
            if gone {
                sessions.remove(session);
            }
        }
        None => {
            if let Some(tx) = lock(&shared.browser).as_ref() {
                let _ = tx.send(Event { method, params });
            }
        }
    }
}

/// Locks a plain mutex, taking the value of a poisoned one: the maps stay whole between
/// statements.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

/// A [`CdpError::Protocol`] names its command: the reader does not know it.
fn named(method: &str, error: CdpError) -> CdpError {
    match error {
        CdpError::Protocol { message, .. } => CdpError::Protocol {
            method: method.to_owned(),
            message,
        },
        other => other,
    }
}

#[cfg(test)]
#[path = "client_tests.rs"]
mod tests;
