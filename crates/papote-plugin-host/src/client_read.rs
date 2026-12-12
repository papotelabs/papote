//! The stdout side of a plugin process (`crate::client`): one JSON-RPC message per line.
//! Responses go to the waiting call, notifications to the host (a handler call's
//! `notifications/progress` to that call, [`crate::client_progress`]), and the process's own
//! requests to the core to [`Requests`], each answered in a task this reader owns, so none
//! outlives it.

use crate::client::{Event, MAX_LINE, Pending};
use crate::client_progress::Progresses;
use crate::host::lock;
use crate::requests::{Refusal, Requests};
use crate::rpc_codes::{NO_METHOD, REFUSED};
use papote_core::plugin::PluginError;
use papote_core::plugin::handler_progress::PROGRESS_NOTIFICATION;
use serde_json::{Value, json};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt};
use tokio::sync::mpsc;

/// How many of a process's requests to the core are answered at once. One past it is refused
/// `-32001` at once: a wasm component is served one message at a time by its runner, so only a
/// native plugin or a runner fault comes near it, and neither may start tasks without bound.
const MAX_REQUESTS_IN_FLIGHT: usize = 64;

/// Reads one line of at most `MAX_LINE` bytes. `Ok(None)` at the end; an error for a longer line.
async fn read_line<R: AsyncBufRead + Unpin>(
    reader: &mut R,
    buf: &mut Vec<u8>,
) -> std::io::Result<Option<()>> {
    buf.clear();
    let n = (&mut *reader)
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', buf)
        .await?;
    if n == 0 {
        return Ok(None);
    }
    if buf.last() != Some(&b'\n') && buf.len() > MAX_LINE {
        return Err(std::io::Error::other(format!(
            "a message over {MAX_LINE} bytes"
        )));
    }
    Ok(Some(()))
}

/// Dispatches stdout until it ends. Returns why reading stopped, if it was a fault.
/// A refusal as a JSON-RPC `error`: its reason code, when it has one, as `data.reason`.
fn error_of(refusal: Refusal) -> Value {
    let mut error = json!({ "code": refusal.code, "message": refusal.message });
    if let Some(reason) = refusal.reason {
        error["data"] = json!({ "reason": reason });
    }
    error
}

pub(crate) async fn read_stdout<R: AsyncBufRead + Unpin>(
    mut reader: R,
    pending: Pending,
    progresses: Progresses,
    out: mpsc::UnboundedSender<String>,
    events: mpsc::UnboundedSender<Event>,
    requests: Option<Requests>,
) -> Option<String> {
    let mut buf = Vec::new();
    // The answers under way. Owned here, so they end with the reader: when the process ends
    // or is killed, a request still waiting (a `grant.ask` on the desk) is dropped with it.
    let mut answering = tokio::task::JoinSet::new();
    loop {
        match read_line(&mut reader, &mut buf).await {
            Ok(None) => return None,
            Err(e) => return Some(e.to_string()),
            Ok(Some(())) => {}
        }
        let text = String::from_utf8_lossy(&buf);
        let text = text.trim();
        if text.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(text) else {
            return Some(format!("wrote a line that is not JSON: {text:.120}"));
        };
        let method = msg.get("method").and_then(Value::as_str);
        let id = msg.get("id").filter(|v| !v.is_null());
        match (method, id) {
            (None, Some(id)) => {
                let waiting = id.as_u64().and_then(|n| lock(&pending).remove(&n));
                if let Some(tx) = waiting {
                    let _ = tx.send(response(&msg));
                }
            }
            // A handler call's progress goes to the call waiting on its token, not to the host.
            (Some(PROGRESS_NOTIFICATION), None) => {
                crate::client_progress::deliver(
                    &progresses,
                    msg.get("params").unwrap_or(&json!({})),
                );
            }
            (Some(method), None) => {
                let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
                let _ = events.send(Event::Notification {
                    method: method.to_owned(),
                    params,
                });
            }
            (Some(method), Some(id)) => {
                answer_request(requests.as_ref(), &mut answering, &out, method, id, &msg);
            }
            (None, None) => {}
        }
    }
}

/// Answers the request `method` (with `id`) the process made: refused when there is no
/// `requests` or too many are under way, else in a task of `answering`.
fn answer_request(
    requests: Option<&Requests>,
    answering: &mut tokio::task::JoinSet<()>,
    out: &mpsc::UnboundedSender<String>,
    method: &str,
    id: &Value,
    msg: &Value,
) {
    // Answered by `crate::requests` (settings for every plugin, secrets for a
    // runner); without it, by none.
    let Some(requests) = requests else {
        let reply = json!({ "jsonrpc": "2.0", "id": id, "error": {
                "code": NO_METHOD, "message": format!("the core answers no {method:?}") } });
        let _ = out.send(reply.to_string());
        return;
    };
    while answering.try_join_next().is_some() {}
    if answering.len() >= MAX_REQUESTS_IN_FLIGHT {
        let reply = json!({ "jsonrpc": "2.0", "id": id, "error": {
                "code": REFUSED, "message": format!(
                    "the core answers at most {MAX_REQUESTS_IN_FLIGHT} requests of a                              plugin at once; ask again once one is answered") } });
        let _ = out.send(reply.to_string());
        return;
    }
    let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
    let (answer, out, id) = (requests(method.to_owned(), params), out.clone(), id.clone());
    // In a task: the answer may wait on the secret store, and stdout must go on.
    answering.spawn(async move {
        let reply = match answer.await {
            Ok(result) => json!({ "jsonrpc": "2.0", "id": id, "result": result }),
            Err(refusal) => json!({ "jsonrpc": "2.0", "id": id,
                    "error": error_of(refusal) }),
        };
        let _ = out.send(reply.to_string());
    });
}

fn response(msg: &Value) -> Result<Value, PluginError> {
    if let Some(err) = msg.get("error") {
        return Err(PluginError::Remote {
            code: err.get("code").and_then(Value::as_i64).unwrap_or(0),
            message: err
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("no message")
                .to_owned(),
            data: err.get("data").cloned(),
        });
    }
    msg.get("result")
        .cloned()
        .ok_or_else(|| PluginError::Protocol("a response with neither result nor error".into()))
}

#[cfg(test)]
#[path = "client_read_tests.rs"]
mod tests;
