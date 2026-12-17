//! Papote's tools for Gemini CLI: a loopback MCP server, streamable HTTP, JSON replies only,
//! the one the CLI providers share ([`papote_provider_cli_common::mcp`]). One listener on
//! `127.0.0.1`, a port the OS chooses, started on the first segment; one route per live
//! segment, `/mcp/<run id>`, with its own bearer credential.
//!
//! Gemini CLI sends no id of its own with a call (Claude Code's `_meta` has one), so a call is
//! matched to the stream by order: the oldest `tool_use` the stream announced and no call has
//! claimed, with the same tool and the same arguments, else the oldest with the same tool. The
//! call is then handed to the engine, which runs it through its gates. The CLI is told to wait
//! a day for a call ([`crate::command::MCP_TIMEOUT_MS`]), so a long call needs no progress.

use crate::segment::Item;
use hyper::Response;
use papote_core::outside::{ToolAnswer, ToolReply, ToolRequest};
use papote_provider_cli_common::lock;
use papote_provider_cli_common::mcp::{
    self as cli, Answer, Dialect, SEEN_WAIT, call_result, dispatch, result_reply, tool_error,
};
use serde_json::Value;
use std::collections::VecDeque;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, oneshot};

/// The endpoint: the shared one, with Gemini CLI's way of matching a call.
pub(crate) type Endpoint = cli::Endpoint<Gemini>;

/// One live segment's route.
pub(crate) type Route = cli::Route<Gemini>;

/// Gemini CLI's part of the endpoint.
pub(crate) struct Gemini;

/// What a route holds besides the shared part.
#[derive(Default)]
pub(crate) struct Extras {
    /// The calls announced on its stream.
    pub seen: Arc<Seen>,
}

/// Starts the endpoint.
pub(crate) trait Start: Sized {
    /// Binds `127.0.0.1` on a port the OS chooses and serves until the process ends.
    fn start() -> impl Future<Output = std::io::Result<Arc<Self>>> + Send;
}

impl Start for Endpoint {
    fn start() -> impl Future<Output = std::io::Result<Arc<Self>>> + Send {
        Endpoint::serve(Gemini)
    }
}

impl Dialect for Gemini {
    type Extra = Extras;
    type Event = Item;
    const CLI: &'static str = "gemini-cli";

    fn request(request: ToolRequest) -> Item {
        Item::Request(request)
    }

    async fn tools_call(
        &self,
        route: Arc<Route>,
        id: Value,
        params: Value,
        _streams: bool,
    ) -> Response<Answer> {
        result_reply(&id, call(&route, &params).await)
    }
}

/// A call the stream announced: its id, Papote's name for the tool, its arguments.
struct Announced {
    id: String,
    name: String,
    input: Value,
}

/// The calls a segment's stream announced and no call has claimed yet.
#[derive(Default)]
pub(crate) struct Seen {
    calls: Mutex<VecDeque<Announced>>,
    added: Notify,
}

impl Seen {
    /// Records an announced call and wakes the calls waiting for one.
    pub fn add(&self, id: &str, name: &str, input: &Value) {
        lock(&self.calls).push_back(Announced {
            id: id.to_owned(),
            name: name.to_owned(),
            input: input.clone(),
        });
        self.added.notify_waiters();
    }

    /// Takes the announced call `name` with `input` stands for ([`Self::take`]), waiting up to
    /// `limit` for it to be announced.
    async fn claim(&self, name: &str, input: &Value, limit: Duration) -> Option<String> {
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
    pub(crate) fn take(&self, name: &str, input: &Value) -> Option<String> {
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

/// Runs a `tools/call` through the engine and answers its result. When the engine holds the
/// result (a card waits, the cap is reached) the call is never answered: it waits until the
/// segment is over, its process killed.
pub(crate) async fn call(route: &Route, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let input = params.get("arguments").cloned().unwrap_or(Value::Null);
    let Some(id) = route.seen.claim(name, &input, SEEN_WAIT).await else {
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
#[path = "mcp_tests.rs"]
mod tests;
