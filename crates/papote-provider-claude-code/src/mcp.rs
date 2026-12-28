//! Papote's tools for Claude Code: a loopback MCP server, streamable HTTP (wiki: Claude Code
//! provider › The endpoint), the one the CLI providers share
//! ([`papote_provider_cli_common::mcp`]). A call is matched to the stream by
//! `_meta["claudecode/toolUseId"]` and handed to the engine, which runs it through its gates.
//! Its `tools/list` also says which definitions Claude Code loads later ([`crate::mcp_list`]).
//!
//! Replies are JSON, but for a `tools/call` still running after one beat whose client takes
//! progress: that one is answered as a stream of progress events, then its response
//! ([`crate::mcp_beat`]), so the client never reads a long call as a dead one. A result that
//! comes after the client gave its call up is handed over with the next one
//! ([`crate::mcp_late`]).

use crate::kept::Offer;
use crate::mcp_beat::{BEAT, Beating, Running};
use crate::mcp_late::Late;
use crate::segment::Item;
use http_body_util::combinators::UnsyncBoxBody;
use hyper::Response;
use hyper::header::{CACHE_CONTROL, CONTENT_TYPE};
use papote_core::outside::{ToolAnswer, ToolReply, ToolRequest};
use papote_core::provider::ToolSpec;
use papote_provider_cli_common::lock;
use papote_provider_cli_common::mcp::{
    self as cli, Answer, Dialect, SEEN_WAIT, call_result, dispatch, result_reply, tool_error,
};
use serde_json::Value;
use std::collections::HashSet;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Notify, oneshot};

/// The endpoint: the shared one, with Claude Code's way of matching a call.
pub(crate) type Endpoint = cli::Endpoint<Claude>;

/// One live segment's route.
pub(crate) type Route = cli::Route<Claude>;

/// Claude Code's part of the endpoint.
pub(crate) struct Claude {
    /// How long a call runs before its answer becomes a stream, and the time between two
    /// progress events of it ([`BEAT`]; shorter in tests).
    beat: Duration,
}

/// What a route holds besides the shared part.
#[derive(Default)]
pub(crate) struct Extras {
    /// The calls announced on its stream.
    pub seen: Arc<Seen>,
    /// The results that came after their call was given up, for the next answered call.
    pub late: Arc<Late>,
    /// What the segment's plan says of its list and of its session's file ([`crate::kept`]);
    /// by default nothing deferred and nothing kept.
    pub offer: Offer,
}

impl Extras {
    /// What the route of a segment planned as `offer` holds.
    pub fn of(offer: Offer) -> Self {
        Self {
            offer,
            ..Self::default()
        }
    }
}

/// Starts the endpoint, with the usual beat or its own.
pub(crate) trait Start: Sized {
    /// Binds `127.0.0.1` on a port the OS chooses and serves until the process ends, the
    /// answer to a long call a stream with a progress event per `beat`.
    fn start_with(beat: Duration) -> impl Future<Output = std::io::Result<Arc<Self>>> + Send;

    /// [`Start::start_with`] the usual [`BEAT`].
    fn start() -> impl Future<Output = std::io::Result<Arc<Self>>> + Send {
        Self::start_with(BEAT)
    }
}

impl Start for Endpoint {
    fn start_with(beat: Duration) -> impl Future<Output = std::io::Result<Arc<Self>>> + Send {
        Endpoint::serve(Claude { beat })
    }
}

impl Dialect for Claude {
    type Extra = Extras;
    type Event = Item;
    const CLI: &'static str = "claude-code";

    fn request(request: ToolRequest) -> Item {
        Item::Request(request)
    }

    /// The tools, those the segment defers marked so, then the one always deferred
    /// ([`crate::mcp_list`]).
    fn listed(extra: &Extras, tools: &[ToolSpec]) -> Vec<Value> {
        crate::mcp_list::listed(&extra.offer, tools)
    }

    /// Answers a `tools/call`: in JSON when its result comes within one beat, or when the
    /// client takes no progress (no `_meta.progressToken`, or no event stream accepted); else
    /// as a stream that sends a progress event per beat until the result ([`Beating`]).
    async fn tools_call(
        &self,
        route: Arc<Route>,
        id: Value,
        params: Value,
        streams: bool,
    ) -> Response<Answer> {
        let since = tokio::time::Instant::now();
        let token = params["_meta"]["progressToken"].clone();
        let name = params["name"].as_str().unwrap_or_default().to_owned();
        let mut running: Running = Box::pin(async move { call(&route, &params).await });
        if !streams || !(token.is_string() || token.is_number()) {
            return result_reply(&id, running.await);
        }
        match tokio::time::timeout(self.beat, &mut running).await {
            Ok(result) => result_reply(&id, result),
            Err(_) => stream(Beating::new(running, self.beat, since, id, token, name)),
        }
    }
}

/// The tool calls a segment's stream announced, which calls wait for.
#[derive(Default)]
pub(crate) struct Seen {
    ids: Mutex<HashSet<String>>,
    added: Notify,
}

impl Seen {
    /// Records an announced call and wakes the calls waiting for it.
    pub fn add(&self, id: &str) {
        lock(&self.ids).insert(id.to_owned());
        self.added.notify_waiters();
    }

    async fn wait(&self, id: &str, limit: Duration) -> bool {
        let waiting = async {
            loop {
                let notified = self.added.notified();
                if lock(&self.ids).contains(id) {
                    return;
                }
                notified.await;
            }
        };
        tokio::time::timeout(limit, waiting).await.is_ok()
    }
}

/// Runs a `tools/call` through the engine and answers its result. When the engine holds the
/// result (a card waits, the cap is reached) the call is never answered: it waits until the
/// segment is over, its process killed. A name the segment does not list goes to the engine
/// too: it answers a tool of the workspace that is not offered with the way to get it, and
/// any other name with `unknown tool` (wiki: Core tools and cards › A missing tool is named).
pub(crate) async fn call(route: &Route, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let Some(id) = params["_meta"]["claudecode/toolUseId"].as_str() else {
        return tool_error("Papote cannot match this call: it has no toolUseId".into());
    };
    if !route.seen.wait(id, SEEN_WAIT).await {
        return tool_error(format!("Papote never saw the call {id} in the stream"));
    }
    let made = |to| -> Box<dyn ToolReply> {
        Box::new(Reply {
            to,
            late: route.late.clone(),
            name: name.to_owned(),
            call: id.to_owned(),
        })
    };
    match dispatch(route, id, made).await {
        Ok(mut answer) => {
            if let Some(note) = route.late.note() {
                answer.content = format!(
                    "{note}\n\n[Papote] The result of this call ({name}):\n{}",
                    answer.content
                );
            }
            call_result(answer)
        }
        Err(error) => error,
    }
}

/// Where a call's result goes: to the call waiting on the endpoint, else to the late results.
struct Reply {
    to: oneshot::Sender<ToolAnswer>,
    late: Arc<Late>,
    /// The tool's wire name and the call's id, to name a late result.
    name: String,
    call: String,
}

impl ToolReply for Reply {
    fn send(self: Box<Self>, answer: ToolAnswer) {
        // No one waits: the client gave the call up, or the segment is gone. Kept for the
        // segment's next answered call; forgotten with the route when there is none.
        if let Err(answer) = self.to.send(answer) {
            self.late.keep(&self.name, &self.call, &answer);
        }
    }
}

/// A reply that is a stream of server-sent events, never cached.
fn stream(body: Beating) -> Response<Answer> {
    let mut r = Response::new(UnsyncBoxBody::new(body));
    if let Ok(v) = "text/event-stream".parse() {
        r.headers_mut().insert(CONTENT_TYPE, v);
    }
    if let Ok(v) = "no-cache".parse() {
        r.headers_mut().insert(CACHE_CONTROL, v);
    }
    r
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
