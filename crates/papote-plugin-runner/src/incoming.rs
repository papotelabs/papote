//! A line the core sent for the component, and when the runner read it.
//!
//! The component serves one message at a time ([`crate::serve`]), so a message may wait its
//! turn behind others. The core counts that wait: its timeout runs from its send. A call that
//! waited longer than the core waits for its answer
//! ([`papote_core::plugin::handler_limit`]) has no caller left when its turn comes, and
//! running it would only hold up the calls behind it. So the router stamps each line as it
//! reads it ([`crate::core::Core::route`], which reads on while the component is inside a
//! call), and the loop measures the wait from that stamp. The core gives a length of time and
//! the runner measures on its own clock: the two processes' clocks are never compared.

use std::time::{Duration, Instant};

use serde_json::Value;

/// A line from the core for the component, with its JSON when it is JSON (a line that is not
/// still reaches the component, which answers it as it sees fit).
pub struct Incoming {
    /// The line as read.
    pub line: String,
    /// The line parsed, once, by [`crate::core::Core::route`].
    pub parsed: Option<Value>,
    /// When the router read the line: before any wait behind other messages, and never
    /// before the core sent it.
    pub arrived: Instant,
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

    /// How long the message has waited its turn at `now`.
    pub fn waited(&self, now: Instant) -> Duration {
        now.saturating_duration_since(self.arrived)
    }
}
