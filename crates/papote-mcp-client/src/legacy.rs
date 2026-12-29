//! The legacy era (wiki: External MCP servers › Legacy requests): the handshake revisions
//! 2025-03-26 to 2025-11-25. `initialize`, then `notifications/initialized`, then every request
//! carries `MCP-Protocol-Version` and the `Mcp-Session-Id` the server gave, kept in memory only.
//!
//! - A `404` to a request that carried a session starts a new session once and sends the
//!   request again **only for `tools/list`**; a `tools/call` is not repeated (it may have run).
//! - On a reply's stream, `notifications/tools/list_changed` marks the list stale, `ping` is
//!   answered, and any other request of the server's is answered `-32601`.
//! - Cancelling a call (Stop, or its limit) sends `notifications/cancelled`, best effort.

use crate::conn::{Conn, within};
use crate::fault::{Fault, server_words};
use crate::rpc::{
    CLIENT_NAME, CLIENT_VERSION, Incoming, METHOD_NOT_FOUND, answer, incoming, modern_error,
    notification, request,
};
use crate::transport::{SESSION_ID, Transport, add_header};
use papote_core::link::ports::Probe;
use papote_core::link::record::{Era, LinkProtocol};
use reqwest::header::HeaderMap;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

/// The handshake revisions Papote speaks.
pub(crate) const LEGACY_VERSIONS: [&str; 3] = ["2025-03-26", "2025-06-18", "2025-11-25"];
/// The revision `initialize` asks for.
pub(crate) const ASKED_VERSION: &str = "2025-06-18";

/// A session the server agreed to.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Session {
    id: Option<String>,
    version: String,
}

impl Session {
    fn headers(&self) -> Result<HeaderMap, Fault> {
        let mut headers = HeaderMap::new();
        add_header(&mut headers, "mcp-protocol-version", &self.version)?;
        if let Some(id) = &self.id {
            add_header(&mut headers, SESSION_ID, id)?;
        }
        Ok(headers)
    }
}

/// One link's legacy session: none until the first request needs one.
pub(crate) struct Legacy {
    conn: Arc<Conn>,
    session: tokio::sync::Mutex<Option<Session>>,
}

impl Legacy {
    /// No session yet, over `conn`.
    pub(crate) fn new(conn: Arc<Conn>) -> Self {
        Self {
            conn,
            session: tokio::sync::Mutex::new(None),
        }
    }

    /// `initialize` afresh (a probe), replacing the session: the server's era, version, name
    /// and instructions.
    pub(crate) async fn initialize(&self) -> Result<Probe, Fault> {
        let mut slot = self.session.lock().await;
        let (session, probe) = self.handshake().await?;
        *slot = Some(session);
        Ok(probe)
    }

    /// One page of `tools/list` from `cursor`. A session the server ended is started again
    /// once and the page asked again.
    pub(crate) async fn list_tools(
        &self,
        cursor: Option<&str>,
        remembered: Option<&LinkProtocol>,
    ) -> Result<Value, Fault> {
        let params = cursor.map_or_else(|| json!({}), |c| json!({ "cursor": c }));
        let mut ended_once = false;
        loop {
            let session = self.session(remembered).await?;
            let id = self.conn.next_id();
            let page = self.exchange(&session, id, "tools/list", params.clone());
            match within(self.conn.limits.exchange, page).await {
                Err(Fault::Status { status: 404, .. }) if session.id.is_some() && !ended_once => {
                    ended_once = true;
                    self.forget(&session).await;
                }
                other => return other.map_err(other_era),
            }
        }
    }

    /// `tools/call` of `tool` with `input`, within `limit` once a call's turn came. Never
    /// repeated; cancelled on the server if it runs out of time or is dropped.
    pub(crate) async fn call_tool(
        &self,
        tool: &str,
        input: &Value,
        limit: Duration,
        remembered: Option<&LinkProtocol>,
    ) -> Result<Value, Fault> {
        let _turn = self
            .conn
            .calls
            .acquire()
            .await
            .map_err(|_| Fault::Words("the link is closing".into()))?;
        let session = self.session(remembered).await?;
        let id = self.conn.next_id();
        let mut cancel = CancelOnDrop {
            transport: self.conn.transport.clone(),
            headers: session.headers()?,
            id,
            limit: self.conn.limits.exchange,
            armed: true,
        };
        let params = json!({ "name": tool, "arguments": input });
        let result = within(limit, self.exchange(&session, id, "tools/call", params)).await;
        if result.as_ref().is_err_and(|f| !f.answered()) {
            return result;
        }
        cancel.armed = false;
        match result {
            Err(Fault::Status { status: 404, .. }) if session.id.is_some() => {
                self.forget(&session).await;
                Err(Fault::Words(
                    "the server ended its session during the call; the call was not repeated"
                        .into(),
                ))
            }
            other => other.map_err(other_era),
        }
    }

    /// Ends the session with `DELETE` (a `405` is fine), best effort within the exchange limit.
    pub(crate) async fn end(&self) -> Result<(), Fault> {
        let Some(session) = self.session.lock().await.take() else {
            return Ok(());
        };
        if session.id.is_none() {
            return Ok(());
        }
        let delete = self.conn.transport.delete(session.headers()?);
        within(self.conn.limits.exchange, delete).await
    }

    /// The session, started when there is none. A version other than the `remembered` one is
    /// news for the registry.
    async fn session(&self, remembered: Option<&LinkProtocol>) -> Result<Session, Fault> {
        let mut slot = self.session.lock().await;
        if let Some(session) = slot.as_ref() {
            return Ok(session.clone());
        }
        let (session, probe) = self.handshake().await?;
        self.conn.set_found(probe.protocol, remembered, true);
        *slot = Some(session.clone());
        Ok(session)
    }

    /// Forgets `ended` unless another request already replaced it.
    async fn forget(&self, ended: &Session) {
        let mut slot = self.session.lock().await;
        if slot.as_ref() == Some(ended) {
            *slot = None;
        }
    }

    /// `initialize` and `notifications/initialized`, within the exchange limit.
    async fn handshake(&self) -> Result<(Session, Probe), Fault> {
        within(self.conn.limits.exchange, self.handshake_unlimited())
            .await
            .map_err(refused_initialize)
    }

    async fn handshake_unlimited(&self) -> Result<(Session, Probe), Fault> {
        let id = self.conn.next_id();
        let params = json!({
            "protocolVersion": ASKED_VERSION,
            "capabilities": {},
            "clientInfo": { "name": CLIENT_NAME, "version": CLIENT_VERSION },
        });
        let message = request(id, "initialize", params);
        let reply = self.conn.transport.post(&message, HeaderMap::new()).await?;
        let session_id = reply.session.clone();
        let result = reply
            .response(id, &mut self.heard(HeaderMap::new()))
            .await?;
        let version = result
            .get("protocolVersion")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !LEGACY_VERSIONS.contains(&version) {
            return Err(Fault::Words(format!(
                "speaks a protocol version Papote does not: {:?}",
                server_words(version)
            )));
        }
        let session = Session {
            id: session_id,
            version: version.to_owned(),
        };
        let initialized = notification("notifications/initialized", json!({}));
        self.conn
            .transport
            .post(&initialized, session.headers()?)
            .await?;
        let text = |key: &str| {
            result
                .pointer(key)
                .and_then(Value::as_str)
                .map(str::to_owned)
        };
        let probe = Probe {
            protocol: LinkProtocol {
                era: Era::Legacy,
                version: session.version.clone(),
            },
            server_name: text("/serverInfo/name"),
            instructions: text("/instructions"),
        };
        Ok((session, probe))
    }

    /// Sends request `id` in `session` and reads its answer.
    async fn exchange(
        &self,
        session: &Session,
        id: u64,
        method: &str,
        params: Value,
    ) -> Result<Value, Fault> {
        let headers = session.headers()?;
        let reply = self
            .conn
            .transport
            .post(&request(id, method, params), headers.clone())
            .await?;
        reply.response(id, &mut self.heard(headers)).await
    }

    /// What is done with a message the server sends on a reply that is not the answer.
    fn heard(&self, headers: HeaderMap) -> impl FnMut(Value) + Send + use<> {
        let conn = self.conn.clone();
        let mut budget = AnswerBudget::new(MAX_ANSWERS_PER_REPLY);
        move |message| match incoming(&message) {
            Incoming::Notification { method } if method == "notifications/tools/list_changed" => {
                conn.list_changed();
            }
            // A server cannot make Papote post without end: past the budget, it is not answered.
            Incoming::Request { .. } if !budget.take() => {}
            Incoming::Request { id, method } => {
                let outcome = if method == "ping" {
                    Ok(json!({}))
                } else {
                    Err((METHOD_NOT_FOUND, "Papote declared no such capability"))
                };
                let reply = answer(&id, outcome);
                send_aside(
                    &conn.transport,
                    reply,
                    headers.clone(),
                    conn.limits.exchange,
                );
            }
            _ => {}
        }
    }
}

/// Most requests of the server's that one reply's stream gets answered.
const MAX_ANSWERS_PER_REPLY: usize = 16;

/// How many more of a server's requests are answered on one reply's stream.
struct AnswerBudget(usize);

impl AnswerBudget {
    fn new(max: usize) -> Self {
        Self(max)
    }

    /// Spends one answer: whether there was one left.
    fn take(&mut self) -> bool {
        match self.0.checked_sub(1) {
            Some(left) => {
                self.0 = left;
                true
            }
            None => false,
        }
    }
}

/// A `4xx` to `initialize`: the server's words, and the one old transport Papote does not speak.
fn refused_initialize(fault: Fault) -> Fault {
    match fault {
        Fault::Status { status, .. } if (400..500).contains(&status) => {
            let said = fault.into_link_error().to_string();
            Fault::Words(format!(
                "{said}; if this is an older SSE-only server, Papote does not support it"
            ))
        }
        other => other,
    }
}

/// An error only a modern server answers, met by a legacy request: the other era's.
fn other_era(fault: Fault) -> Fault {
    match fault {
        Fault::Status { ref body, .. } => match modern_error(body.as_ref()) {
            Some(error) => Fault::OtherEra(Box::new(Fault::Rpc(error))),
            None => fault,
        },
        Fault::Rpc(error) if error.is_modern() => Fault::OtherEra(Box::new(Fault::Rpc(error))),
        other => other,
    }
}

/// POSTs `message` without waiting for it, best effort: an answer to the server, a cancel.
fn send_aside(transport: &Transport, message: Value, headers: HeaderMap, limit: Duration) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    let transport = transport.clone();
    runtime.spawn(async move {
        // Best effort: nobody waits on it, and a failure changes nothing.
        let _ = within(limit, transport.post(&message, headers)).await;
    });
}

/// Sends `notifications/cancelled` for request `id` when dropped armed: the call ran out of
/// time or its future was dropped (Stop) before the server answered.
struct CancelOnDrop {
    transport: Transport,
    headers: HeaderMap,
    id: u64,
    limit: Duration,
    armed: bool,
}

impl Drop for CancelOnDrop {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let params = json!({ "requestId": self.id, "reason": "cancelled by Papote" });
        let message = notification("notifications/cancelled", params);
        let headers = std::mem::take(&mut self.headers);
        send_aside(&self.transport, message, headers, self.limit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_gets_a_bounded_number_of_answers() {
        let mut budget = AnswerBudget::new(MAX_ANSWERS_PER_REPLY);
        let granted = (0..MAX_ANSWERS_PER_REPLY * 4)
            .filter(|_| budget.take())
            .count();
        assert_eq!(granted, MAX_ANSWERS_PER_REPLY);
        assert!(!budget.take());
    }
}
