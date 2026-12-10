//! Progress of a long handler call, MCP's progress pattern (`_meta.progressToken`, then
//! `notifications/progress`), for a view's `plugin.call` that asks for it (`progress: true`).
//!
//! The host then puts a token in the call's `params._meta.progressToken`: the JSON-RPC id of
//! that message, a number. Only then: a plugin that reads its params strictly would refuse a
//! `_meta` it never asked for, so a call without `progress` is sent as before, under the fixed
//! handler timeout. While it works, the plugin may send `notifications/progress`
//! `{ progressToken, progress, total?, message? }`. Each valid one moves the call's deadline to
//! a full handler timeout (15 s) from then, never past [`HANDLER_PROGRESS_CAP`] from the call's
//! start, and is passed on to the view that made the call, at most one each
//! [`PROGRESS_FORWARD_GAP`] (the server notification [`PLUGIN_CALL_PROGRESS`]). Progress for a
//! token the host is not waiting on (unknown, finished, another process's) is ignored. Tool
//! calls get no token: they have their own 120 s and the provider's heartbeat.

use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;

/// MCP's progress notification, sent by the plugin.
pub const PROGRESS_NOTIFICATION: &str = "notifications/progress";

/// The key of `params._meta` that carries the token, and of the notification's params.
pub const PROGRESS_TOKEN: &str = "progressToken";

/// The server notification that carries a handler call's progress to the shell.
pub const PLUGIN_CALL_PROGRESS: &str = "plugin.callProgress";

/// The longest a handler call may run however much progress it reports: past it the call is a
/// timeout, as a silent one is after the handler timeout.
pub const HANDLER_PROGRESS_CAP: Duration = Duration::from_secs(10 * 60);

/// The shortest gap between two progress messages passed on to the view (4 a second); the
/// newest one waiting goes out when the gap ends, the ones it replaced never.
pub const PROGRESS_FORWARD_GAP: Duration = Duration::from_millis(250);

/// The longest `message` passed on, in characters; a longer one is cut.
pub const PROGRESS_MESSAGE_MAX_CHARS: usize = 200;

/// One progress report of a handler call, as checked by the host.
#[derive(Debug, Clone, PartialEq)]
pub struct HandlerProgress {
    /// How far the work is: finite, at least 0. Meant to grow; not enforced.
    pub progress: f64,
    /// The amount `progress` reaches when done, when known: finite, at least 0.
    pub total: Option<f64>,
    /// What it is doing, one line, at most [`PROGRESS_MESSAGE_MAX_CHARS`] characters; control
    /// characters are made spaces.
    pub message: Option<String>,
}

/// Where the host passes a view call's progress: called on the host's task, so it must not
/// block (the server queues a notification on the caller's connection).
pub type ProgressSink = Arc<dyn Fn(HandlerProgress) + Send + Sync>;

impl HandlerProgress {
    /// Reads the params of a `notifications/progress`: its token and the report. Refuses, with
    /// the reason, a token that is not a non-negative integer (the host gives only those) and a
    /// `progress` or `total` that is not a finite number at least 0.
    pub fn from_plugin(params: &Value) -> Result<(u64, Self), String> {
        let token = params
            .get(PROGRESS_TOKEN)
            .and_then(Value::as_u64)
            .ok_or("no `progressToken` the host gave")?;
        let amount = |key: &str| -> Result<Option<f64>, String> {
            match params.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(v) => match v.as_f64() {
                    Some(n) if n.is_finite() && n >= 0.0 => Ok(Some(n)),
                    _ => Err(format!("`{key}` must be a number at least 0")),
                },
            }
        };
        let progress = amount("progress")?.ok_or("no `progress`")?;
        let total = amount("total")?;
        let message = match params.get("message") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) => Some(one_line(text)),
            Some(_) => return Err("`message` must be a string".into()),
        };
        Ok((
            token,
            Self {
                progress,
                total,
                message,
            },
        ))
    }
}

/// `text` cut to [`PROGRESS_MESSAGE_MAX_CHARS`], its control characters made spaces.
fn one_line(text: &str) -> String {
    text.chars()
        .take(PROGRESS_MESSAGE_MAX_CHARS)
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_report_is_read_with_its_token() {
        let (token, p) = HandlerProgress::from_plugin(&json!({
            "progressToken": 7, "progress": 2, "total": 5.5, "message": "Cloning" }))
        .unwrap();
        assert_eq!(token, 7);
        assert_eq!(
            p,
            HandlerProgress {
                progress: 2.0,
                total: Some(5.5),
                message: Some("Cloning".into())
            }
        );
        let (_, bare) =
            HandlerProgress::from_plugin(&json!({ "progressToken": 1, "progress": 0 })).unwrap();
        assert_eq!(bare.total, None);
        assert_eq!(bare.message, None);
    }

    #[test]
    fn a_bad_report_is_refused() {
        for bad in [
            json!({ "progress": 1 }),
            json!({ "progressToken": "7", "progress": 1 }),
            json!({ "progressToken": -1, "progress": 1 }),
            json!({ "progressToken": 7 }),
            json!({ "progressToken": 7, "progress": -1 }),
            json!({ "progressToken": 7, "progress": "1" }),
            json!({ "progressToken": 7, "progress": 1, "total": -2 }),
            json!({ "progressToken": 7, "progress": 1, "message": 3 }),
            json!("progress"),
        ] {
            assert!(HandlerProgress::from_plugin(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_message_is_one_bounded_line() {
        let long = format!("a\nb\u{1b}[31m{}", "é".repeat(500));
        let (_, p) = HandlerProgress::from_plugin(
            &json!({ "progressToken": 1, "progress": 1, "message": long }),
        )
        .unwrap();
        let message = p.message.unwrap();
        assert_eq!(message.chars().count(), PROGRESS_MESSAGE_MAX_CHARS);
        assert!(message.starts_with("a b [31m"), "{message}");
    }
}
