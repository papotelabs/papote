//! What the runner sends back for the component's answer to one message.
//!
//! The component's `rpc.handle` answer is plugin code's output, so it is checked before it
//! reaches the core: the core matches answers to requests by `id` and drops a plugin that
//! writes a line that is not JSON (Plugin runtime › Protocol). An answer with another request's
//! id would settle that other request with forged data. So a request gets exactly one answer
//! with its own id, and a notification none. And it fits on one line the host reads
//! ([`MAX_LINE`]): a longer one would make the host stop the plugin.

use papote_core::plugin::mcp::MAX_LINE;
use serde_json::{Value, json};

/// `-32005`, plugin unavailable (wiki: Backend design, the error codes).
pub const UNAVAILABLE: i64 = -32005;

/// What to do with the component's answer.
#[derive(Debug, PartialEq)]
pub enum Relay {
    /// Send this line.
    Send(String),
    /// Send nothing (a notification, answered or not); the text, when some, is for the log.
    Nothing(Option<String>),
    /// Answer the request with a `-32005` `protocol` error; the text is for the log.
    Protocol(String),
}

/// Checks `answer`, the component's answer to a message whose `id` is given (`None` for a
/// notification or a line that was not JSON). Kept: a JSON object with that `id`, no `method`,
/// and exactly one of `result` and `error`, re-serialised on one line.
pub fn check(id: Option<&Value>, answer: Option<&str>) -> Relay {
    let Some(id) = id else {
        return Relay::Nothing(answer.map(|_| "an answer to a notification was dropped".into()));
    };
    let Some(answer) = answer else {
        return Relay::Protocol("no answer to a request".into());
    };
    let Ok(value) = serde_json::from_str::<Value>(answer) else {
        return Relay::Protocol(format!("an answer that is not JSON: {answer:.120}"));
    };
    let Some(object) = value.as_object() else {
        return Relay::Protocol(format!("an answer that is not an object: {answer:.120}"));
    };
    if object.get("id") != Some(id) {
        return Relay::Protocol(format!("an answer with another id: {answer:.120}"));
    }
    if object.contains_key("method") {
        return Relay::Protocol(format!("a request instead of an answer: {answer:.120}"));
    }
    if object.contains_key("result") == object.contains_key("error") {
        return Relay::Protocol(format!(
            "an answer without exactly one of result and error: {answer:.120}"
        ));
    }
    let line = value.to_string();
    if line.len() > MAX_LINE {
        // The host would stop the plugin for it: refused here, the component kept.
        return Relay::Protocol(format!(
            "an answer of {} bytes, over the {MAX_LINE} a line may hold",
            line.len()
        ));
    }
    Relay::Send(line)
}

/// The `-32005` answer to request `id` whose call ended for `reason` (`timeout`,
/// `unavailable`, `protocol`).
pub fn failure(id: Value, reason: &str) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": UNAVAILABLE,
            "message": format!("the plugin's call ended: {reason}"),
            "data": { "reason": reason },
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn protocol(relay: Relay) -> bool {
        matches!(relay, Relay::Protocol(_))
    }

    #[test]
    fn a_good_answer_is_kept_on_one_line() {
        let id = json!(3);
        assert_eq!(
            check(
                Some(&id),
                Some("{\"jsonrpc\":\"2.0\",\n\"id\":3,\"result\":{}}")
            ),
            Relay::Send(r#"{"id":3,"jsonrpc":"2.0","result":{}}"#.into())
        );
        let err = r#"{"id":3,"error":{"code":-32601,"message":"no"}}"#;
        assert!(matches!(check(Some(&id), Some(err)), Relay::Send(_)));
    }

    #[test]
    fn answers_off_the_protocol_are_refused() {
        let id = json!(3);
        for bad in [
            r#"{"id":4,"result":{}}"#,
            r#"{"id":"3","result":{}}"#,
            r#"{"result":{}}"#,
            r#"{"id":3,"method":"x"}"#,
            r#"{"method":"status.changed"}"#,
            r#"{"id":3}"#,
            r#"{"id":3,"result":{},"error":{}}"#,
            r#"[{"id":3,"result":{}}]"#,
            "not json",
            "",
        ] {
            assert!(protocol(check(Some(&id), Some(bad))), "{bad}");
        }
        assert!(protocol(check(Some(&id), None)));
    }

    #[test]
    fn an_answer_over_the_line_limit_is_refused() {
        let id = json!(3);
        let answer = |n: usize| format!(r#"{{"id":3,"result":"{}"}}"#, "x".repeat(n));
        let overhead = r#"{"id":3,"result":""}"#.len();
        assert!(matches!(
            check(Some(&id), Some(&answer(MAX_LINE - overhead))),
            Relay::Send(_)
        ));
        assert!(protocol(check(
            Some(&id),
            Some(&answer(MAX_LINE - overhead + 1))
        )));
    }

    #[test]
    fn a_notification_gets_nothing_sent() {
        assert_eq!(check(None, None), Relay::Nothing(None));
        assert!(matches!(
            check(None, Some(r#"{"id":1,"result":{}}"#)),
            Relay::Nothing(Some(_))
        ));
    }

    #[test]
    fn a_failed_call_is_32005_with_its_reason() {
        let f = failure(json!(7), "protocol");
        assert_eq!(f["error"]["code"], -32005);
        assert_eq!(f["error"]["data"]["reason"], "protocol");
        assert_eq!(f["id"], 7);
    }
}
