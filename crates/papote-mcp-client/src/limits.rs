//! The sizes and times an outside server is held to (wiki: External MCP servers › Limits and
//! cancel), so a server cannot hold a connection or fill memory.

use papote_core::plugin::mcp::MAX_LINE;
use std::time::Duration;

/// What one client allows each server. [`Limits::default`] is the spec's; tests shorten the
/// times.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Opening a connection (resolving the name included).
    pub connect: Duration,
    /// One `initialize` (with its `notifications/initialized`) or one page of `tools/list`.
    pub exchange: Duration,
    /// A JSON reply's body, or one SSE event, in bytes: more fails the request.
    pub max_body: usize,
    /// One streamed (SSE) reply, from its first byte to the answer, however often the server
    /// sends something on the way: a stream that is still talking is not an idle one.
    pub stream: Duration,
    /// `tools/call`s to one link at a time; more wait their turn.
    pub calls_per_link: usize,
}

/// The longest error body read to quote the server's words.
pub(crate) const MAX_ERROR_BODY: usize = 64 * 1024;

impl Default for Limits {
    fn default() -> Self {
        Self {
            connect: Duration::from_secs(10),
            exchange: Duration::from_secs(10),
            max_body: MAX_LINE,
            stream: Duration::from_secs(600),
            calls_per_link: 4,
        }
    }
}
