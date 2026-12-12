//! The JSON-RPC 2.0 messages of MCP, as both eras write them: requests and notifications
//! Papote sends, and the reading of what a server sends back on a reply.

use serde_json::{Value, json};

/// The client's name in `clientInfo`.
pub(crate) const CLIENT_NAME: &str = "papote";
/// The client's version in `clientInfo`: Papote's.
pub(crate) const CLIENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// JSON-RPC's "method not found", the answer to a server's request for a capability Papote
/// did not declare (sampling, roots, elicitation).
pub(crate) const METHOD_NOT_FOUND: i64 = -32601;

/// The error codes only a modern-era server answers (`HeaderMismatch`,
/// `MissingRequiredClientCapabilityError`, `UnsupportedProtocolVersionError`): a legacy request
/// that meets one reached a modern server.
const MODERN_ERRORS: [i64; 3] = [-32020, -32021, UNSUPPORTED_VERSION];

/// `UnsupportedProtocolVersionError`: its `data.supported` lists the versions the server speaks.
pub(crate) const UNSUPPORTED_VERSION: i64 = -32022;

/// A request: an `id`, a `method`, its `params`.
pub(crate) fn request(id: u64, method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params })
}

/// A notification: a `method` and its `params`, no answer awaited.
pub(crate) fn notification(method: &str, params: Value) -> Value {
    json!({ "jsonrpc": "2.0", "method": method, "params": params })
}

/// The answer to a server's request `id`: its `result`, or an `error` of `code`.
pub(crate) fn answer(id: &Value, outcome: Result<Value, (i64, &str)>) -> Value {
    match outcome {
        Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
        Err((code, message)) => {
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
        }
    }
}

/// A JSON-RPC `error` object a server answered.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct RpcError {
    /// Its `code`.
    pub(crate) code: i64,
    /// Its `message`, as the server wrote it.
    pub(crate) message: String,
    /// Its `data`, if any.
    pub(crate) data: Option<Value>,
}

impl RpcError {
    fn read(error: &Value) -> Self {
        Self {
            code: error.get("code").and_then(Value::as_i64).unwrap_or(0),
            message: error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned(),
            data: error.get("data").cloned(),
        }
    }

    /// Whether only a modern-era server answers it.
    pub(crate) fn is_modern(&self) -> bool {
        MODERN_ERRORS.contains(&self.code)
    }
}

/// What a message a server sent is.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Incoming {
    /// The answer to the request `id` (a number of Papote's): its result or its error.
    Response {
        /// The request's id, when it is one Papote can have sent.
        id: Option<u64>,
        /// The `result`, or the `error`.
        outcome: Result<Value, RpcError>,
    },
    /// A request of the server's own, to be answered with its `id`.
    Request {
        /// Its `id`, as the server wrote it.
        id: Value,
        /// Its `method`.
        method: String,
    },
    /// A notification of the server's.
    Notification {
        /// Its `method`.
        method: String,
    },
    /// Not a JSON-RPC message.
    Other,
}

/// Reads one message.
pub(crate) fn incoming(message: &Value) -> Incoming {
    let method = message.get("method").and_then(Value::as_str);
    let id = message.get("id").filter(|id| !id.is_null());
    match (method, id) {
        (Some(method), Some(id)) => Incoming::Request {
            id: id.clone(),
            method: method.to_owned(),
        },
        (Some(method), None) => Incoming::Notification {
            method: method.to_owned(),
        },
        (None, _) => {
            let outcome = match (message.get("result"), message.get("error")) {
                (Some(result), None) => Ok(result.clone()),
                (None, Some(error)) => Err(RpcError::read(error)),
                _ => return Incoming::Other,
            };
            Incoming::Response {
                id: id.and_then(Value::as_u64),
                outcome,
            }
        }
    }
}

/// The modern-era error a non-`2xx` reply's body holds, if it holds one.
pub(crate) fn modern_error(body: Option<&Value>) -> Option<RpcError> {
    let error = RpcError::read(body?.get("error")?);
    error.is_modern().then_some(error)
}

/// The modern-era error a reply of `status` with `body` holds: one of [`modern_error`], or a
/// `404` carrying "method not found", which tells a modern server that lacks a method from an
/// address that hosts no MCP endpoint.
pub(crate) fn modern_reply(status: u16, body: Option<&Value>) -> Option<RpcError> {
    if let Some(error) = modern_error(body) {
        return Some(error);
    }
    let error = RpcError::read(body?.get("error")?);
    (status == 404 && error.code == METHOD_NOT_FOUND).then_some(error)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_told_apart() {
        let response = json!({ "jsonrpc": "2.0", "id": 3, "result": { "a": 1 } });
        assert_eq!(
            incoming(&response),
            Incoming::Response {
                id: Some(3),
                outcome: Ok(json!({ "a": 1 }))
            }
        );
        let error = json!({ "id": 4, "error": { "code": -32022, "message": "no" } });
        let Incoming::Response {
            outcome: Err(e), ..
        } = incoming(&error)
        else {
            panic!("an error response");
        };
        assert!(e.is_modern());
        let ping = json!({ "id": "s1", "method": "ping" });
        assert!(matches!(incoming(&ping), Incoming::Request { method, .. } if method == "ping"));
        let changed = json!({ "method": "notifications/tools/list_changed" });
        assert!(matches!(incoming(&changed), Incoming::Notification { .. }));
        assert_eq!(incoming(&json!({ "id": 1 })), Incoming::Other);
        assert!(modern_error(Some(&error)).is_some());
        let legacy = json!({ "error": { "code": -32600, "message": "bad" } });
        assert!(modern_error(Some(&legacy)).is_none());
        assert!(modern_error(None).is_none());
    }
}
