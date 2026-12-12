//! A long handler's progress (wiki: Plugin runtime › Long handler calls): a view's call that
//! asked for progress carries a token in `params._meta.progressToken`; each
//! `notifications/progress` sent with it while the handler works gives the call a full handler
//! timeout (15 s) from then, within 10 minutes in all, and reaches the view that made the call.
//! A call without a token (a view's that did not ask, a tool call, a status item, a slot
//! contributor) cannot report: [`ProgressToken::of`] is `None`.
//!
//! On `wasm32` a report goes out **at once**, through `host.notify`, while the handler still
//! runs; the [`Outbox`](crate::Outbox)'s other notifications wait for the answer. Natively it
//! is queued in the outbox, so a test reads it with `messages()`.
//!
//! ```
//! use papote_plugin_sdk::{Outbox, ProgressToken};
//! use serde_json::json;
//!
//! let params = json!({ "path": "big.log", "_meta": { "progressToken": 7 } });
//! let mut out = Outbox::default();
//! if let Some(token) = ProgressToken::of(&params) {
//!     out.progress(&token, 1.0, Some(4.0), Some("Reading big.log"));
//! }
//! assert!(out.messages()[0].contains(r#""progressToken":7"#));
//! ```

use crate::outbox::Outbox;
use crate::rpc::notification;
use serde_json::{Value, json};

/// The notification a handler sends to report progress.
pub const PROGRESS_NOTIFICATION: &str = "notifications/progress";

/// The token of the handler call being served, as Papote gave it.
#[derive(Debug, Clone, PartialEq)]
pub struct ProgressToken(Value);

impl ProgressToken {
    /// The token in a handler's `params._meta.progressToken`; `None` when the call has none.
    pub fn of(params: &Value) -> Option<Self> {
        let token = params.get("_meta")?.get("progressToken")?;
        (token.is_string() || token.is_number()).then(|| Self(token.clone()))
    }
}

impl Outbox {
    /// Reports the progress of the handler call `token` names: `progress` so far (a number
    /// at least 0, meant to grow), out of `total` when known, with a one-line `message` (Papote
    /// cuts it at 200 characters). Sent at once on `wasm32`, queued natively (module docs).
    /// Report at least once each 15 s to keep a long call alive, and not more than a few times
    /// a second: the view hears at most 4 a second.
    pub fn progress(
        &mut self,
        token: &ProgressToken,
        progress: f64,
        total: Option<f64>,
        message: Option<&str>,
    ) {
        let mut params = json!({ "progressToken": token.0, "progress": progress });
        if let Some(total) = total {
            params["total"] = json!(total);
        }
        if let Some(message) = message {
            params["message"] = json!(message);
        }
        let line = notification(PROGRESS_NOTIFICATION, params);
        #[cfg(target_arch = "wasm32")]
        crate::component::host::notify(&line);
        #[cfg(not(target_arch = "wasm32"))]
        self.notify_line(line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_call_with_a_token_can_report() {
        assert_eq!(ProgressToken::of(&json!({ "a": 1 })), None);
        assert_eq!(ProgressToken::of(&json!({ "_meta": {} })), None);
        assert_eq!(
            ProgressToken::of(&json!({ "_meta": { "progressToken": {} } })),
            None
        );
        assert!(ProgressToken::of(&json!({ "_meta": { "progressToken": "t1" } })).is_some());
    }

    #[test]
    fn a_report_is_the_mcp_notification_with_the_calls_token() {
        let token = ProgressToken::of(&json!({ "_meta": { "progressToken": 7 } })).unwrap();
        let mut out = Outbox::default();
        out.progress(&token, 2.0, Some(5.0), Some("Indexing"));
        out.progress(&token, 3.0, None, None);
        let sent: Vec<Value> = out
            .messages()
            .iter()
            .map(|m| serde_json::from_str(m).unwrap())
            .collect();
        assert_eq!(
            sent,
            [
                json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": {
                    "progressToken": 7, "progress": 2.0, "total": 5.0, "message": "Indexing" } }),
                json!({ "jsonrpc": "2.0", "method": "notifications/progress", "params": {
                    "progressToken": 7, "progress": 3.0 } }),
            ]
        );
    }
}
