//! Papote's tools for Codex CLI: a loopback MCP server, streamable HTTP, JSON replies only,
//! the one the CLI providers share ([`papote_provider_cli_common::mcp`]). One listener on
//! `127.0.0.1`, a port the OS chooses, started on the first segment; one route per live
//! segment, `/mcp/<run id>`, with its own bearer credential.
//!
//! The CLI sends no id of its own with a call, so a call is matched to the stream by order: the
//! oldest `mcp_tool_call` the stream announced and no call has claimed, with the same tool and
//! the same arguments, else the oldest with the same tool
//! ([`papote_provider_cli_common::seen`]). The call is then handed to the engine, which runs it
//! through its gates. The CLI is told to wait a day for a call
//! ([`crate::command::TOOL_TIMEOUT_SECS`]), so a long call needs no progress.

use crate::segment::Item;
use hyper::Response;
use papote_core::outside::ToolRequest;
use papote_provider_cli_common::mcp::{self as cli, Answer, Dialect, result_reply};
use papote_provider_cli_common::seen::{Seen, call_by_order};
use serde_json::Value;
use std::future::Future;
use std::sync::Arc;

/// The endpoint: the shared one, with Codex's way of matching a call.
pub(crate) type Endpoint = cli::Endpoint<Codex>;

/// One live segment's route.
pub(crate) type Route = cli::Route<Codex>;

/// Codex's part of the endpoint.
pub(crate) struct Codex;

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
        Endpoint::serve(Codex)
    }
}

impl Dialect for Codex {
    type Extra = Extras;
    type Event = Item;
    const CLI: &'static str = "codex";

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
        result_reply(&id, call_by_order(&route, &route.seen, &params).await)
    }
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
