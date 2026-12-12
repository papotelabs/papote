//! JSON-RPC 2.0 as Papote speaks it with a plugin (wiki: Plugin runtime › Protocol): reading one
//! message, writing an answer or a notification, and the error codes. [`Server`](crate::Server)
//! uses these; a plugin that reads its messages itself uses them directly.

use serde_json::{Value, json};
use std::fmt;

/// The message is not JSON.
pub const PARSE_ERROR: i64 = -32700;
/// The message is JSON but no request or notification (no `method`).
pub const INVALID_REQUEST: i64 = -32600;
/// No handler of that name: Papote shows "no method …".
pub const METHOD_NOT_FOUND: i64 = -32601;
/// The params are not what the handler takes; the message says which one and why.
pub const INVALID_PARAMS: i64 = -32602;
/// A handler could not do what it was asked (a file gone, a refusal): the message is for the
/// person, and the view shows it. The first of JSON-RPC's server-defined codes.
pub const HANDLER_FAILED: i64 = -32000;

/// A handler's failure, answered as a JSON-RPC error. Build it with a constructor, which picks
/// the code; `?` on a `Result<_, String>` gives a [`HANDLER_FAILED`] one.
#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    /// One of the codes of this module, or the plugin's own.
    pub code: i64,
    /// One sentence for the person, or for the view to act on.
    pub message: String,
    /// Sent as the error's `data` when set: what a view needs beyond the message.
    pub data: Option<Value>,
}

impl RpcError {
    /// An error with any code.
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            data: None,
        }
    }

    /// [`INVALID_PARAMS`]: the arguments are wrong, and the message says how.
    pub fn invalid_params(message: impl Into<String>) -> Self {
        Self::new(INVALID_PARAMS, message)
    }

    /// [`HANDLER_FAILED`]: the handler could not do it.
    pub fn failed(message: impl Into<String>) -> Self {
        Self::new(HANDLER_FAILED, message)
    }

    /// [`METHOD_NOT_FOUND`] for `method`: what a plugin answers for a name it has no handler of.
    pub fn no_method(method: &str) -> Self {
        Self::new(METHOD_NOT_FOUND, format!("no method {method}"))
    }

    /// The same error carrying `data`.
    pub fn with_data(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }
}

impl From<String> for RpcError {
    fn from(message: String) -> Self {
        Self::failed(message)
    }
}

impl From<&str> for RpcError {
    fn from(message: &str) -> Self {
        Self::failed(message)
    }
}

impl fmt::Display for RpcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.message, self.code)
    }
}

impl std::error::Error for RpcError {}

/// One message from Papote, read. A request has an `id` and must be answered with it; a
/// notification has none and is never answered.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    /// The request's id, as sent (a number or a string); `None` for a notification.
    pub id: Option<Value>,
    /// The method's name.
    pub method: String,
    /// The params, `Null` when the message had none.
    pub params: Value,
}

impl Message {
    /// Reads `text`. Its `Err` is the answer to send back: a parse error, or an invalid request
    /// for JSON that names no method (`None` when that came without an id, so nothing is sent).
    pub fn parse(text: &str) -> Result<Message, Option<String>> {
        let Ok(mut value) = serde_json::from_str::<Value>(text) else {
            return Err(Some(error(
                Value::Null,
                &RpcError::new(PARSE_ERROR, "parse error"),
            )));
        };
        let id = value.get_mut("id").map(Value::take);
        let Some(method) = value
            .get("method")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            let invalid = RpcError::new(INVALID_REQUEST, "the message names no method");
            return Err(id.map(|id| error(id, &invalid)));
        };
        let params = value
            .get_mut("params")
            .map(Value::take)
            .unwrap_or(Value::Null);
        Ok(Message { id, method, params })
    }
}

/// The answer to request `id`: its result or its error, as one line of JSON.
pub fn answer(id: Value, outcome: Result<Value, RpcError>) -> String {
    match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string(),
        Err(e) => error(id, &e),
    }
}

/// The error answer to request `id`.
pub fn error(id: Value, e: &RpcError) -> String {
    let mut body = json!({ "code": e.code, "message": e.message });
    if let Some(data) = &e.data {
        body["data"] = data.clone();
    }
    json!({ "jsonrpc": "2.0", "id": id, "error": body }).to_string()
}

/// A notification to Papote, as one line of JSON. [`Outbox`](crate::Outbox) builds the ones
/// Papote knows; this is for another.
pub fn notification(method: &str, params: Value) -> String {
    json!({ "jsonrpc": "2.0", "method": method, "params": params }).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parsed(text: &str) -> Value {
        serde_json::from_str(text).unwrap()
    }

    #[test]
    fn reads_requests_and_notifications() {
        let m = Message::parse(r#"{"jsonrpc":"2.0","id":"a","method":"roll","params":{"n":1}}"#)
            .unwrap();
        assert_eq!(
            (m.id, m.method.as_str(), m.params),
            (Some(json!("a")), "roll", json!({ "n": 1 }))
        );
        let n =
            Message::parse(r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#).unwrap();
        assert_eq!((n.id, n.params), (None, Value::Null));
    }

    #[test]
    fn a_bad_message_is_answered_or_dropped() {
        let not_json = Message::parse("{").unwrap_err().unwrap();
        assert_eq!(parsed(&not_json)["error"]["code"], PARSE_ERROR);
        assert_eq!(parsed(&not_json)["id"], Value::Null);
        let no_method = Message::parse(r#"{"id":3}"#).unwrap_err().unwrap();
        assert_eq!(parsed(&no_method)["error"]["code"], INVALID_REQUEST);
        assert_eq!(parsed(&no_method)["id"], 3);
        assert_eq!(Message::parse(r#"{"result":1}"#), Err(None));
    }

    #[test]
    fn answers_carry_the_id_and_one_of_result_and_error() {
        assert_eq!(
            parsed(&answer(json!(7), Ok(json!({})))),
            json!({ "jsonrpc": "2.0", "id": 7, "result": {} })
        );
        let e = RpcError::failed("gone").with_data(json!({ "reason": "not-found" }));
        assert_eq!(
            parsed(&answer(json!(7), Err(e))),
            json!({ "jsonrpc": "2.0", "id": 7, "error": { "code": -32000, "message": "gone", "data": { "reason": "not-found" } } })
        );
        assert_eq!(
            parsed(&error(json!(1), &RpcError::no_method("x")))["error"]["message"],
            "no method x"
        );
    }

    #[test]
    fn a_string_is_a_handler_failure() {
        let e: RpcError = String::from("no").into();
        assert_eq!(e.code, HANDLER_FAILED);
        assert_eq!(RpcError::invalid_params("bad").code, INVALID_PARAMS);
        assert_eq!(e.to_string(), "no (-32000)");
    }
}
