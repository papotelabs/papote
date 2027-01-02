//! View relays (wiki: Plugin system › Runtime, View relays): the calls the component says it
//! answers only by relaying one `browser.*` request, their params its own ([`RELAYS_META`] in
//! its `initialize` answer, `papote_plugin_sdk::Relay`). The router answers them itself, beside
//! the component, which serves one message at a time ([`crate::serve`]): the Browser tab's tab
//! list and **Stop sharing** then never wait behind an agent's `wait_for`.
//!
//! Nothing is checked more loosely: the request goes to the core as the component's own would
//! while serving that call, with the call's id as the one served ([`Core::browser`]), so the
//! core checks the grant and the caller (the person's view, an agent) exactly as it does for
//! the component. The component could send that same request; it only no longer has to be free
//! for it. What a relay may name is bounded here: a `browser.*` request, a call that is not the
//! protocol's (`initialize`, `ping`, a `…/…` method such as `tools/call`), at most
//! [`MOST_RELAYS`] of them, at most [`AT_ONCE`] running: past that a call goes to the component
//! as before.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::Duration;

use papote_core::plugin::browser::BROWSER_PREFIX;
use papote_core::plugin::handler_limit::take_limit;
use papote_core::plugin::sandbox::HANDLER_CALL_MS;
use serde_json::{Map, Value, json};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::Core;
use crate::answer::{self, Relay as Checked, failure};

/// The key of the `initialize` answer's `_meta` that lists the relays.
pub const RELAYS_META: &str = "papote/relays";

/// The most relays a component may list; the rest are dropped.
pub const MOST_RELAYS: usize = 64;

/// The most relayed calls running at once; another goes to the component.
pub const AT_ONCE: usize = 8;

/// The code of a relayed request Papote refused, as the component answers it.
const REFUSED: i64 = -32002;
/// The code of a relayed call whose params do not fit its relay.
const INVALID_PARAMS: i64 = -32602;

/// One relayed call: the request it becomes and the params it takes.
#[derive(Debug, Clone, PartialEq)]
struct Entry {
    request: String,
    keys: Vec<String>,
    required: Vec<String>,
    with: Map<String, Value>,
}

struct Table {
    entries: HashMap<String, Entry>,
    /// How long a relayed call may take when the core gave no limit: the handler limit.
    limit: Duration,
}

/// The relays the component listed, and the calls running.
pub struct Relays {
    table: RwLock<Table>,
    running: Arc<Semaphore>,
}

impl Default for Relays {
    /// None listed yet: every call goes to the component.
    fn default() -> Self {
        Self {
            table: RwLock::new(Table {
                entries: HashMap::new(),
                limit: Duration::from_millis(HANDLER_CALL_MS),
            }),
            running: Arc::new(Semaphore::new(AT_ONCE)),
        }
    }
}

/// A relayed call the router took: run it with [`Job::run`].
pub struct Job {
    id: u64,
    method: String,
    call: Result<(String, Value), (i64, String)>,
    limit: Duration,
    _running: OwnedSemaphorePermit,
}

impl Relays {
    /// Reads the relays listed in `answer`, the component's answer to `initialize` (JSON text),
    /// in place of any known; each relayed call runs under `limit` unless the core gave one. An
    /// entry off the rules is dropped, and said on the log.
    pub fn learn(&self, answer: &str, limit: Duration) {
        let answer: Value = serde_json::from_str(answer).unwrap_or_default();
        let listed = answer
            .pointer("/result/_meta")
            .and_then(|m| m.get(RELAYS_META));
        let mut entries = HashMap::new();
        match listed {
            None => {}
            Some(Value::Array(items)) => {
                if items.len() > MOST_RELAYS {
                    eprintln!(
                        "runner: {} relays listed, the first {MOST_RELAYS} kept",
                        items.len()
                    );
                }
                for item in items.iter().take(MOST_RELAYS) {
                    match entry(item) {
                        Ok((method, entry)) => {
                            entries.insert(method, entry);
                        }
                        Err(why) => eprintln!("runner: a relay dropped: {why}"),
                    }
                }
            }
            Some(other) => eprintln!("runner: {RELAYS_META} is not a list: {other:.120}"),
        }
        let mut table = self.table.write().unwrap_or_else(|p| p.into_inner());
        *table = Table { entries, limit };
    }

    /// The relayed call `message` is, when it is a request (a number id) of a relayed method
    /// and fewer than [`AT_ONCE`] run; `None`: the component answers it.
    pub(super) fn take(&self, message: &Value) -> Option<Job> {
        let id = message.get("id")?.as_u64()?;
        let method = message.get("method")?.as_str()?;
        let table = self.table.read().unwrap_or_else(|p| p.into_inner());
        let entry = table.entries.get(method)?;
        let running = self.running.clone().try_acquire_owned().ok()?;
        let mut message = message.clone();
        let limit = take_limit(&mut message).flatten().unwrap_or(table.limit);
        let call = params_of(method, entry, message.get("params"));
        Some(Job {
            id,
            method: method.to_owned(),
            call: call.map(|params| (entry.request.clone(), params)),
            limit,
            _running: running,
        })
    }
}

/// A listed relay, checked.
fn entry(item: &Value) -> Result<(String, Entry), String> {
    let text = |key: &str| {
        item.get(key)
            .and_then(Value::as_str)
            .ok_or_else(|| format!("its {key} is not a string: {item:.120}"))
    };
    let (method, request) = (text("method")?, text("request")?);
    if method.is_empty() || method.contains('/') || matches!(method, "initialize" | "ping") {
        return Err(format!("{method:?} is the protocol's, never relayed"));
    }
    if !request.starts_with(BROWSER_PREFIX) {
        return Err(format!("{method}: {request:?} is not a browser request"));
    }
    let names = |key: &str| -> Result<Vec<String>, String> {
        match item.get(key) {
            None | Some(Value::Null) => Ok(Vec::new()),
            Some(Value::Array(list)) => list
                .iter()
                .map(|k| k.as_str().map(str::to_owned))
                .collect::<Option<Vec<_>>>()
                .ok_or_else(|| format!("{method}: its {key} are not all strings")),
            Some(_) => Err(format!("{method}: its {key} is not a list")),
        }
    };
    let (keys, required) = (names("keys")?, names("required")?);
    if keys.iter().any(|k| k == "_meta") {
        return Err(format!("{method}: _meta is the host's, never a param"));
    }
    if let Some(missing) = required.iter().find(|k| !keys.contains(k)) {
        return Err(format!(
            "{method}: required {missing} is not among its keys"
        ));
    }
    let with = match item.get("with") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(with)) => with.clone(),
        Some(_) => return Err(format!("{method}: its with is not an object")),
    };
    let entry = Entry {
        request: request.to_owned(),
        keys,
        required,
        with,
    };
    Ok((method.to_owned(), entry))
}

/// The request's params for a call of `method` with `params`: its `with`, then its keys the
/// call gave (a `null` as absent). Refused: params that are not an object, a key it does not
/// take (`_meta` is the host's, and ignored), a required one missing.
fn params_of(method: &str, entry: &Entry, params: Option<&Value>) -> Result<Value, (i64, String)> {
    let invalid = |why: String| Err((INVALID_PARAMS, format!("{method}: {why}")));
    let empty = Map::new();
    let given = match params {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(given)) => given,
        Some(_) => return invalid("the params must be an object".into()),
    };
    if let Some(stray) = given
        .keys()
        .find(|k| *k != "_meta" && !entry.keys.contains(k))
    {
        return invalid(format!("unknown parameter {stray}"));
    }
    let mut out = entry.with.clone();
    for key in &entry.keys {
        match given.get(key) {
            None | Some(Value::Null) if entry.required.contains(key) => {
                return invalid(format!("{key} is required"));
            }
            None | Some(Value::Null) => {}
            Some(value) => {
                out.insert(key.clone(), value.clone());
            }
        }
    }
    Ok(Value::Object(out))
}

impl Job {
    /// Relays the request and sends the call's answer: Papote's answer as its result, its
    /// refusal as `-32002`, a wait past the call's limit as a call that ran past it
    /// (`timeout`).
    pub async fn run(self, core: &Core) {
        let id = json!(self.id);
        let answer = match self.call {
            Err((code, message)) => {
                json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
            }
            Ok((request, params)) => {
                let params = params.to_string();
                let asked = core.browser(&request, Some(self.id), &params);
                match tokio::time::timeout(self.limit, asked).await {
                    Ok(Ok(result)) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
                    Ok(Err(why)) => json!({ "jsonrpc": "2.0", "id": id,
                        "error": { "code": REFUSED, "message": why } }),
                    Err(_) => {
                        eprintln!(
                            "runner: {}: relayed, not answered within {} ms",
                            self.method,
                            self.limit.as_millis()
                        );
                        failure(id.clone(), "timeout")
                    }
                }
            }
        };
        let line = match answer::check(Some(&id), Some(&answer.to_string())) {
            Checked::Send(line) => line,
            Checked::Nothing(why) => {
                eprintln!("runner: {}: {why:?}", self.method);
                failure(id, "protocol").to_string()
            }
            Checked::Protocol(why) => {
                eprintln!("runner: {}: {why}", self.method);
                failure(id, "protocol").to_string()
            }
        };
        if let Err(e) = core.lines.send(&line) {
            eprintln!("runner: {}: cannot answer: {e}", self.method);
        }
    }
}

#[cfg(test)]
#[path = "core_relays_tests.rs"]
mod tests;
