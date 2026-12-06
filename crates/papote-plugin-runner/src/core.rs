//! The runner's side of the channel to the core, beyond relaying: its own requests (a secret's
//! value, [`SECRET_READ`]; the plugin's settings, [`SETTINGS_GET`]; its slot calls,
//! [`SLOT_CALL`], and slot lists, [`SLOT_LIST`]; the Claude Code provider's status,
//! [`CLAUDE_STATUS`]; the core's browser, [`BROWSER_PREFIX`], terminals, [`TERMINAL_PREFIX`],
//! and runs, [`RUN_PREFIX`]) and its `activity` notifications.
//!
//! The core's messages and the answers to the runner's requests share stdin. A reader task
//! takes every line: an answer whose id is one of the runner's (`runner-<n>`, a string the
//! core never uses for its own requests, which are numbers) settles that request; any other
//! line goes, in order, to the loop that hands messages to the component. So a request the
//! runner makes while the component is inside a call is answered although that call holds the
//! loop.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use papote_core::plugin::activity::{ACTIVITY, Activity};
use papote_core::plugin::browser::{BROWSER_PREFIX, RelayedRequest};
use papote_core::plugin::claude_status::CLAUDE_STATUS;
use papote_core::plugin::live_grant::{GRANT_UPDATE, LiveGrant};
use papote_core::plugin::run::RUN_PREFIX;
use papote_core::plugin::sandbox::TOOL_CALL_MS;
use papote_core::plugin::secrets::SECRET_READ;
use papote_core::plugin::settings::SETTINGS_GET;
use papote_core::plugin::slot_call::SLOT_CALL;
use papote_core::plugin::slot_list::SLOT_LIST;
use papote_core::plugin::terminal::TERMINAL_PREFIX;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, BufReader};
use tokio::sync::{mpsc, oneshot};

use crate::state::Lines;

/// The prefix of the ids of the runner's own requests.
const ID_PREFIX: &str = "runner-";

/// How long the core may take to answer the runner.
const ANSWER_LIMIT: Duration = Duration::from_secs(30);

type Pending = Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// A line from the core for the component, with its JSON when it is JSON (a line that is not
/// still reaches the component, which answers it as it sees fit).
pub struct Incoming {
    /// The line as read.
    pub line: String,
    /// The line parsed, once, by [`Core::route`].
    pub parsed: Option<Value>,
}

impl Incoming {
    /// The request's id, when it has one.
    pub fn id(&self) -> Option<&Value> {
        self.parsed.as_ref()?.get("id")
    }

    /// The method, or `""` for a line that names none.
    pub fn method(&self) -> &str {
        self.parsed
            .as_ref()
            .and_then(|v| v.get("method"))
            .and_then(Value::as_str)
            .unwrap_or_default()
    }
}

/// Requests to the core and reports to it. Shared by every host function.
pub struct Core {
    lines: Lines,
    pending: Pending,
    next: AtomicU64,
}

impl Core {
    /// Over the channel `lines` writes to.
    pub fn new(lines: Lines) -> Arc<Self> {
        Arc::new(Self {
            lines,
            pending: Mutex::default(),
            next: AtomicU64::new(1),
        })
    }

    /// Reads `input` (the lines after the start configuration) until it ends: answers to the
    /// runner's requests settle them; the core's [`GRANT_UPDATE`] goes to `on_grant` at once,
    /// even while the component is inside a call, and never to the component; every other line
    /// is sent on, in order. The receiver ends when `input` does, which ends the runner.
    pub fn route<R: AsyncRead + Unpin + Send + 'static>(
        self: &Arc<Self>,
        input: tokio::io::Lines<BufReader<R>>,
        on_grant: impl Fn(LiveGrant) + Send + 'static,
    ) -> mpsc::UnboundedReceiver<Incoming> {
        let (tx, rx) = mpsc::unbounded_channel();
        let core = self.clone();
        tokio::spawn(async move {
            let mut input = input;
            while let Ok(Some(line)) = input.next_line().await {
                // Parsed once, here: the router and the loop that hands it on read the same.
                let parsed = serde_json::from_str::<Value>(&line).ok();
                if let Some(message) = &parsed {
                    if core.settle(message) {
                        continue;
                    }
                    match grant_update(message) {
                        Some(Ok(live)) => {
                            on_grant(live);
                            continue;
                        }
                        Some(Err(why)) => {
                            eprintln!("runner: {GRANT_UPDATE} dropped: {why}");
                            continue;
                        }
                        None => {}
                    }
                }
                if tx.send(Incoming { line, parsed }).is_err() {
                    break;
                }
            }
            // stdin is gone: no answer will come.
            for (_, waiting) in lock(&core.pending).drain() {
                let _ = waiting.send(Err("the core closed the channel".into()));
            }
        });
        rx
    }

    /// Settles a request of the runner's if `message` answers one.
    fn settle(&self, message: &Value) -> bool {
        let Some(id) = message.get("id").and_then(Value::as_str) else {
            return false;
        };
        if message.get("method").is_some() || !id.starts_with(ID_PREFIX) {
            return false;
        }
        let Some(waiting) = lock(&self.pending).remove(id) else {
            eprintln!("runner: an answer to no request of the runner's: {id}");
            return true;
        };
        let answer = match (message.get("result"), message.get("error")) {
            (Some(result), None) => Ok(result.clone()),
            (_, Some(error)) => Err(error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("the core refused")
                .to_owned()),
            (None, None) => Err("the core's answer has neither result nor error".into()),
        };
        let _ = waiting.send(answer);
        true
    }

    /// Sends `method` to the core and waits for its answer.
    pub async fn request(&self, method: &str, params: Value) -> Result<Value, String> {
        self.request_within(method, params, ANSWER_LIMIT).await
    }

    /// As [`Core::request`], waiting at most `limit`.
    async fn request_within(
        &self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, String> {
        let id = format!("{ID_PREFIX}{}", self.next.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id.clone(), tx);
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(e) = self.lines.send(&line.to_string()) {
            lock(&self.pending).remove(&id);
            return Err(format!("cannot reach the core: {e}"));
        }
        match tokio::time::timeout(limit, rx).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err("the core closed the channel".into()),
            Err(_) => {
                lock(&self.pending).remove(&id);
                Err("the core did not answer in time".into())
            }
        }
    }

    /// The value of the plugin's secret `id`, from the core (which logs the read).
    pub async fn secret(&self, id: &str) -> Result<String, String> {
        let answer = self.request(SECRET_READ, json!({ "id": id })).await?;
        answer
            .get("value")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| "the core's answer has no value".into())
    }

    /// The plugin's settings, from the core ([`SETTINGS_GET`]).
    pub async fn settings(&self) -> Result<Value, String> {
        let answer = self.request(SETTINGS_GET, json!({})).await?;
        if answer.is_object() {
            Ok(answer)
        } else {
            Err("the core's answer is not an object".into())
        }
    }

    /// Relays the plugin's `slot.call` ([`SLOT_CALL`]); `params` must be a JSON object as text.
    pub async fn slot_call(&self, params: &str) -> Result<Value, String> {
        self.object_request(SLOT_CALL, params).await
    }

    /// Relays the plugin's `slot.list` ([`SLOT_LIST`]); `params` must be a JSON object as text.
    pub async fn slot_list(&self, params: &str) -> Result<Value, String> {
        self.object_request(SLOT_LIST, params).await
    }

    /// Relays the plugin's `claude.status` ([`CLAUDE_STATUS`]); `params` must be a JSON object
    /// as text. The core checks `refresh`.
    pub async fn claude_status(&self, params: &str) -> Result<Value, String> {
        self.object_request(CLAUDE_STATUS, params).await
    }

    /// Relays the plugin's `browser.*` request `method` ([`BROWSER_PREFIX`]); `params` must
    /// be a JSON object as text. `serving` is the id of the core's message the runner serves
    /// now, which the core turns into whose page it is: the runner fills it, never the plugin
    /// (wiki: Browser plugin, decision 14). The core checks the grant and the params. It may
    /// wait as long as a tool call may run: an `open` waits for the page to load.
    pub async fn browser(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        if !method.starts_with(BROWSER_PREFIX) {
            return Err(format!("{method:?} is not a browser request"));
        }
        self.for_caller(method, serving, params).await
    }

    /// Relays the plugin's `terminal.*` request `method` ([`TERMINAL_PREFIX`]) as
    /// [`Core::browser`] relays the browser's: `serving` is filled by the runner, never the
    /// plugin, and the core turns it into the agent's conversation or the person (wiki:
    /// Terminal plugin, Decision 1). The core checks the `terminal` grant at each request, so
    /// a grant widened or narrowed while the runner runs applies at once. It may wait as long
    /// as a tool call may run: a `write` may wait for the program's output.
    pub async fn terminal(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        if !method.starts_with(TERMINAL_PREFIX) {
            return Err(format!("{method:?} is not a terminal request"));
        }
        self.for_caller(method, serving, params).await
    }

    /// Relays the plugin's `run.*` request `method` ([`RUN_PREFIX`]) as [`Core::terminal`]
    /// relays the terminals': `serving` is filled by the runner, never the plugin, and the core
    /// turns it into the agent's conversation or the person (wiki: Runner plugin, Where the
    /// processes live). The core checks the `run` grant at each request. It may wait as long as
    /// a tool call may run: a `stop` waits for the process tree to end.
    pub async fn run(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        if !method.starts_with(RUN_PREFIX) {
            return Err(format!("{method:?} is not a run request"));
        }
        self.for_caller(method, serving, params).await
    }

    /// Sends `method` with `params`, JSON object text the plugin gave, wrapped with the id of
    /// the message the runner serves ([`RelayedRequest`]), waiting as long as a tool call may.
    async fn for_caller(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        let params = object(method, params)?;
        let relayed = serde_json::to_value(RelayedRequest { serving, params })
            .map_err(|e| format!("{method}: {e}"))?;
        let limit = Duration::from_millis(TOOL_CALL_MS);
        self.request_within(method, relayed, limit).await
    }

    /// Sends `method` with `params`, JSON object text the plugin gave, refused here when it
    /// is not one.
    async fn object_request(&self, method: &str, params: &str) -> Result<Value, String> {
        self.request(method, object(method, params)?).await
    }

    /// Tells the core about one use; also on the runner's stderr, so the plugin's log shows it.
    pub fn report(&self, activity: &Activity) {
        eprintln!("runner: {activity}");
        let line =
            json!({ "jsonrpc": "2.0", "method": ACTIVITY, "params": activity.runner_params() });
        if let Err(e) = self.lines.send(&line.to_string()) {
            eprintln!("runner: cannot report an activity: {e}");
        }
    }
}

/// `params`, JSON text the plugin gave for `method`, when it is an object.
fn object(method: &str, params: &str) -> Result<Value, String> {
    let params: Value = serde_json::from_str(params)
        .map_err(|e| format!("{method}: the params are not JSON: {e}"))?;
    if params.is_object() {
        Ok(params)
    } else {
        Err(format!("{method}: the params must be an object"))
    }
}

/// The grant in `message` when it is the core's [`GRANT_UPDATE`] notification; `None` for
/// any other message.
fn grant_update(message: &Value) -> Option<Result<LiveGrant, String>> {
    if message.get("method").and_then(Value::as_str) != Some(GRANT_UPDATE)
        || message.get("id").is_some()
    {
        return None;
    }
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(serde_json::from_value(params).map_err(|e| e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncBufReadExt;

    #[tokio::test]
    async fn answers_to_the_runner_are_taken_and_the_rest_passed_on() -> Result<(), String> {
        let core = Core::new(Lines::sink());
        let input = concat!(
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
            "\n",
            r#"{"jsonrpc":"2.0","id":"runner-1","result":{"value":"s3cret"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/cancelled","params":{}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"grant.update","params":{"network":[],"programs":[],"secrets":["token"]}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"grant.update","params":{"network":"x"}}"#,
            "\n",
        );
        let lines = BufReader::new(input.as_bytes()).lines();
        let asking = core.clone();
        let secret = tokio::spawn(async move { asking.secret("token").await });
        // The request is registered before the answer is read.
        tokio::time::sleep(Duration::from_millis(50)).await;
        let (grants, got) = std::sync::mpsc::channel();
        let mut rx = core.route(lines, move |live| {
            let _ = grants.send(live);
        });
        let mut passed = Vec::new();
        while let Some(incoming) = rx.recv().await {
            passed.push(incoming.line);
        }
        assert_eq!(passed.len(), 2, "{passed:?}");
        let live = got.try_recv().map_err(|e| e.to_string())?;
        assert_eq!(live.secrets, vec!["token".to_owned()]);
        assert!(got.try_recv().is_err(), "a malformed update is dropped");
        assert!(passed[0].contains("tools/list"));
        assert!(passed[1].contains("cancelled"));
        let value = secret.await.map_err(|e| e.to_string())?;
        assert_eq!(value, Ok("s3cret".to_owned()));
        Ok(())
    }
}

#[cfg(test)]
#[path = "core_hostile_tests.rs"]
mod hostile_tests;
