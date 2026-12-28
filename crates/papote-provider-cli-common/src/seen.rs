//! Matching a call to the stream, for the CLIs that send no id of their own with a call (Codex,
//! Gemini): the oldest call the stream announced and no call has claimed, with the same tool
//! and the same arguments, else the oldest with the same tool. [`call_by_order`] is the
//! dialect's `tools/call` then.

use crate::lock;
use crate::mcp::{Dialect, SEEN_WAIT, call_result, dispatch, tool_error};
use papote_core::outside::{ToolAnswer, ToolReply};
use serde_json::Value;
use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::{Notify, oneshot};

/// A call the stream announced: its id, Papote's name for the tool, its arguments.
pub struct Announced {
    /// The call's id.
    pub id: String,
    /// Papote's name for the tool.
    pub name: String,
    /// Its arguments.
    pub input: Value,
}

impl Announced {
    /// A call announced as `id`, for the tool `name`, with `input`, copied from borrowed parts.
    pub fn new(id: &str, name: &str, input: &Value) -> Self {
        Self {
            id: id.to_owned(),
            name: name.to_owned(),
            input: input.clone(),
        }
    }
}

/// The calls a segment's stream announced and no call has claimed yet.
#[derive(Default)]
pub struct Seen {
    calls: Mutex<VecDeque<Announced>>,
    added: Notify,
}

impl Seen {
    /// Records an announced call and wakes the calls waiting for one.
    pub fn add(&self, id: &str, name: &str, input: &Value) {
        lock(&self.calls).push_back(Announced::new(id, name, input));
        self.added.notify_waiters();
    }

    /// Takes the announced call `name` with `input` stands for ([`Self::take`]), waiting up to
    /// `limit` for it to be announced.
    pub async fn claim(&self, name: &str, input: &Value, limit: Duration) -> Option<String> {
        let waiting = async {
            loop {
                let notified = self.added.notified();
                if let Some(id) = self.take(name, input) {
                    return id;
                }
                notified.await;
            }
        };
        tokio::time::timeout(limit, waiting).await.ok()
    }

    /// The oldest unclaimed call of `name` with the same arguments, else the oldest of `name`.
    pub fn take(&self, name: &str, input: &Value) -> Option<String> {
        let mut calls = lock(&self.calls);
        let same = |a: &Announced| a.name == name && same_input(&a.input, input);
        let at = calls
            .iter()
            .position(same)
            .or_else(|| calls.iter().position(|a| a.name == name))?;
        calls.remove(at).map(|a| a.id)
    }
}

/// Arguments compare as JSON; no arguments and an empty object are the same.
fn same_input(a: &Value, b: &Value) -> bool {
    let empty = |v: &Value| v.is_null() || v.as_object().is_some_and(|o| o.is_empty());
    a == b || (empty(a) && empty(b))
}

/// Runs a `tools/call` of `params` through the engine, matched to a call `seen` holds, and
/// answers its result. When the engine holds the result (a card waits, the cap is reached) the
/// call is never answered: it waits until the segment is over, its process killed.
pub async fn call_by_order<D: Dialect>(
    route: &crate::mcp::Route<D>,
    seen: &Seen,
    params: &Value,
) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let input = params.get("arguments").cloned().unwrap_or(Value::Null);
    let Some(id) = seen.claim(name, &input, SEEN_WAIT).await else {
        return tool_error(format!("Papote never saw a call of {name} in the stream"));
    };
    match dispatch(route, &id, |to| -> Box<dyn ToolReply> {
        Box::new(Reply(to))
    })
    .await
    {
        Ok(answer) => call_result(answer),
        Err(error) => error,
    }
}

/// Where a call's result goes: to the call waiting on the endpoint. Dropped when no one waits
/// (the segment is gone).
struct Reply(oneshot::Sender<ToolAnswer>);

impl ToolReply for Reply {
    fn send(self: Box<Self>, answer: ToolAnswer) {
        let _ = self.0.send(answer);
    }
}

#[cfg(test)]
#[path = "seen_tests.rs"]
mod tests;
