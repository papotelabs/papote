//! The runner's side of the channel to the core, beyond relaying: its own requests (a secret's
//! value, [`SECRET_READ`]; the plugin's settings, [`SETTINGS_GET`]; its slot calls,
//! [`SLOT_CALL`], and slot lists, [`SLOT_LIST`]; the Claude Code provider's status,
//! [`CLAUDE_STATUS`]; its own provider's, [`PROVIDER_STATUS`], and a check of it, [`PROVIDER_DETECT`]; where the Anthropic API key is, [`ANTHROPIC_STATUS`]; the core's browser, [`BROWSER_PREFIX`], terminals, [`TERMINAL_PREFIX`],
//! runs, [`RUN_PREFIX`], and automations, [`AUTOMATION_PREFIX`]) and its `activity`
//! notifications.
//!
//! The core's messages and the answers to the runner's requests share stdin. A reader task
//! takes every line: an answer whose id is one of the runner's (`runner-<n>`, a string the
//! core never uses for its own requests, which are numbers) settles that request; a call the
//! component listed as a relay is answered here ([`relays`]); any other line goes, in order, to
//! the loop that hands messages to the component. So a request the runner makes while the
//! component is inside a call is answered although that call holds the loop.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use papote_core::automation::AUTOMATION_PREFIX;
use papote_core::plugin::activity::{ACTIVITY, Activity};
use papote_core::plugin::anthropic_status::ANTHROPIC_STATUS;
use papote_core::plugin::browser::{BROWSER_PREFIX, BROWSER_REQUEST_ACCESS, RelayedRequest};
use papote_core::plugin::claude_status::CLAUDE_STATUS;
use papote_core::plugin::confirm_ask::CONFIRM_PREFIX;
use papote_core::plugin::conversation_tags::CONVERSATION_PREFIX;
use papote_core::plugin::grant_desk::{GRANT_ASK, GrantAskAnswer};
use papote_core::plugin::live_grant::{GRANT_UPDATE, LiveGrant};
use papote_core::plugin::provider_detect::PROVIDER_DETECT;
use papote_core::plugin::provider_status::PROVIDER_STATUS;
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

use crate::incoming::Incoming;
use crate::state::Lines;

/// The prefix of the ids of the runner's own requests.
const ID_PREFIX: &str = "runner-";

/// How long the core may take to answer the runner.
const ANSWER_LIMIT: Duration = Duration::from_secs(30);

/// How long the core may take to answer a [`GRANT_ASK`]: the person is asked, and the call's
/// own timeout is paused meanwhile; the call ending ends the wait.
const GRANT_ASK_LIMIT: Duration = Duration::from_secs(3600);

/// How long the core may take to answer a `confirm.ask`: the person's own go-ahead, which has no
/// cap of its own (a deploy confirmed after lunch). Only a bound on the runner's bookkeeping.
const CONFIRM_LIMIT: Duration = Duration::from_secs(30 * 24 * 3600);

type Pending = Mutex<HashMap<String, oneshot::Sender<Result<Value, String>>>>;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// Requests to the core and reports to it. Shared by every host function.
pub struct Core {
    lines: Lines,
    pending: Pending,
    next: AtomicU64,
    /// Set once [`Core::route`] reads the core's answers: before it, nobody could answer a
    /// question that waits for the person, so none is asked.
    routed: std::sync::atomic::AtomicBool,
    /// The calls the component listed as relays, which the router answers itself.
    relays: relays::Relays,
}

impl Core {
    /// Over the channel `lines` writes to.
    pub fn new(lines: Lines) -> Arc<Self> {
        Arc::new(Self {
            lines,
            pending: Mutex::default(),
            next: AtomicU64::new(1),
            routed: std::sync::atomic::AtomicBool::new(false),
            relays: relays::Relays::default(),
        })
    }

    /// The calls the component listed as relays ([`relays`]): the loop hands it the
    /// component's `initialize` answer.
    pub fn relays(&self) -> &relays::Relays {
        &self.relays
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
        self.routed.store(true, Ordering::SeqCst);
        let core = self.clone();
        tokio::spawn(async move {
            let mut input = input;
            while let Ok(Some(line)) = input.next_line().await {
                // Before the line waits its turn: the loop counts that wait ([`Incoming`]).
                let arrived = Instant::now();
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
                    // A relayed call is answered beside the component, never behind it.
                    if let Some(job) = core.relays.take(message) {
                        let core = core.clone();
                        tokio::spawn(async move { job.run(&core).await });
                        continue;
                    }
                }
                let incoming = Incoming {
                    line,
                    parsed,
                    arrived,
                };
                if tx.send(incoming).is_err() {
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

    /// As [`Core::request`], waiting at most `limit`. Refused at once before [`Core::route`]
    /// reads stdin (a component's start function calling an import): nobody would read the
    /// answer. The request is forgotten however the wait ends, the caller's future dropped
    /// included (its call timed out), so no entry waits for an answer that never comes.
    async fn request_within(
        &self,
        method: &str,
        params: Value,
        limit: Duration,
    ) -> Result<Value, String> {
        if !self.routed.load(Ordering::SeqCst) {
            return Err(format!(
                "{method} is not available while the plugin starts: call it from a request"
            ));
        }
        let id = format!("{ID_PREFIX}{}", self.next.fetch_add(1, Ordering::Relaxed));
        let (tx, rx) = oneshot::channel();
        lock(&self.pending).insert(id.clone(), tx);
        let _forget = Forget {
            pending: &self.pending,
            id: &id,
        };
        let line = json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params });
        if let Err(e) = self.lines.send(&line.to_string()) {
            return Err(format!("cannot reach the core: {e}"));
        }
        match tokio::time::timeout(limit, rx).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err("the core closed the channel".into()),
            Err(_) => Err("the core did not answer in time".into()),
        }
    }

    /// How many of the runner's requests wait for an answer.
    #[cfg(test)]
    fn waiting(&self) -> usize {
        lock(&self.pending).len()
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

    /// Relays the plugin's `provider.status` ([`PROVIDER_STATUS`]); `params` must be a JSON
    /// object as text. The core checks that the provider is the plugin's own, and `refresh`.
    pub async fn provider_status(&self, params: &str) -> Result<Value, String> {
        self.object_request(PROVIDER_STATUS, params).await
    }

    /// Relays the plugin's `provider.detect` ([`PROVIDER_DETECT`]); `params` must be a JSON
    /// object as text. The core checks the grant and that the provider is the plugin's own.
    pub async fn provider_detect(&self, params: &str) -> Result<Value, String> {
        self.object_request(PROVIDER_DETECT, params).await
    }

    /// Relays the plugin's `anthropic.status` ([`ANTHROPIC_STATUS`]); `params` must be a JSON
    /// object as text.
    pub async fn anthropic_status(&self, params: &str) -> Result<Value, String> {
        self.object_request(ANTHROPIC_STATUS, params).await
    }

    /// Relays the plugin's `browser.*` request `method` ([`BROWSER_PREFIX`]); `params` must
    /// be a JSON object as text. `serving` is the id of the core's message the runner serves
    /// now, which the core turns into whose page it is: the runner fills it, never the plugin
    /// (wiki: Browser plugin, decision 14). The core checks the grant and the params. It may
    /// wait as long as a tool call may run: an `open` waits for the page to load. A
    /// `request_access` may wait on the person's card, as a `confirm.ask` does: as long as
    /// they take ([`CONFIRM_LIMIT`]), the call ending ending it first.
    pub async fn browser(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        if !method.starts_with(BROWSER_PREFIX) {
            return Err(format!("{method:?} is not a browser request"));
        }
        if method == BROWSER_REQUEST_ACCESS {
            let relayed = relayed(method, serving, params)?;
            return self.request_within(method, relayed, CONFIRM_LIMIT).await;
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

    /// Relays the plugin's `conversation.*` request `method` ([`CONVERSATION_PREFIX`]) as
    /// [`Core::run`] relays the runs': `serving` is filled by the runner, never the plugin, and
    /// the core turns it into the conversation whose tool call is served.
    pub async fn conversation(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        if !method.starts_with(CONVERSATION_PREFIX) {
            return Err(format!("{method:?} is not a conversation request"));
        }
        self.for_caller(method, serving, params).await
    }

    /// Relays the plugin's `automation.*` request `method` ([`AUTOMATION_PREFIX`]) as
    /// [`Core::run`] relays the runs'. The core checks the `automation` grant at each request
    /// and answers the plugin's own three methods only: what approves an automation or starts
    /// a run is the person's, and never passes here.
    pub async fn automation(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        if !method.starts_with(AUTOMATION_PREFIX) {
            return Err(format!("{method:?} is not an automation request"));
        }
        self.for_caller(method, serving, params).await
    }

    /// Relays the plugin's `confirm.*` request `method` ([`CONFIRM_PREFIX`]) as
    /// [`Core::conversation`] relays its family: `serving` is filled by the runner, never the
    /// plugin. The person may take as long as they need: the wait is bounded only by
    /// [`CONFIRM_LIMIT`], and the call ending (a stop, the process gone) ends it first.
    pub async fn confirm(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        if !method.starts_with(CONFIRM_PREFIX) {
            return Err(format!("{method:?} is not a confirm request"));
        }
        let relayed = relayed(method, serving, params)?;
        self.request_within(method, relayed, CONFIRM_LIMIT).await
    }

    /// Asks the core whether the plugin may reach `item` (a value such as
    /// `network:https://quay.io`) that its permissions do not list ([`GRANT_ASK`]), holding the
    /// access until the agent's approval level and the person have answered. `serving` is the
    /// id of the message served, filled by the runner. Any failure to ask (an older core, a
    /// closed channel) is [`GrantAskAnswer::Unavailable`]: the access is refused as it was
    /// before the question existed. The core pauses the call's own timeout while it waits.
    pub async fn grant_ask(&self, item: &str, serving: Option<u64>) -> GrantAskAnswer {
        if !self.routed.load(Ordering::SeqCst) {
            return GrantAskAnswer::Unavailable;
        }
        let params = RelayedRequest {
            serving,
            params: json!({ "item": item }),
        };
        let Ok(params) = serde_json::to_value(params) else {
            return GrantAskAnswer::Unavailable;
        };
        match self
            .request_within(GRANT_ASK, params, GRANT_ASK_LIMIT)
            .await
        {
            Ok(answer) => serde_json::from_value(answer).unwrap_or(GrantAskAnswer::Unavailable),
            Err(_) => GrantAskAnswer::Unavailable,
        }
    }

    /// Sends `method` with `params`, JSON object text the plugin gave, wrapped with the id of
    /// the message the runner serves ([`RelayedRequest`]), waiting as long as a tool call may.
    async fn for_caller(
        &self,
        method: &str,
        serving: Option<u64>,
        params: &str,
    ) -> Result<Value, String> {
        let relayed = relayed(method, serving, params)?;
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

/// Removes a request of the runner's from the pending ones when dropped (a no-op once its
/// answer settled it).
struct Forget<'a> {
    pending: &'a Pending,
    id: &'a str,
}

impl Drop for Forget<'_> {
    fn drop(&mut self) {
        lock(self.pending).remove(self.id);
    }
}

/// `params`, JSON object text the plugin gave for `method`, wrapped with the id of the message
/// the runner serves ([`RelayedRequest`]).
fn relayed(method: &str, serving: Option<u64>, params: &str) -> Result<Value, String> {
    let params = object(method, params)?;
    serde_json::to_value(RelayedRequest { serving, params }).map_err(|e| format!("{method}: {e}"))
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

#[path = "core_accounts.rs"]
mod accounts;

#[path = "core_relays.rs"]
pub mod relays;

#[cfg(test)]
#[path = "core_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "core_hostile_tests.rs"]
mod hostile_tests;
