//! Streamable HTTP, the part both eras share (wiki: External MCP servers › The transport): each
//! message is a `POST` to the link's one URL; the reply is JSON, an SSE stream read until the
//! response with the request's id, or a `202` with no body for a notification. A `3xx` is never
//! followed; a `401` (or a `403` for scope) asks for a sign-in; every body and event is held to
//! the size limit. The era's own headers are the caller's; the link's credential is added
//! here, to every request, read at that moment ([`Auth`]): a request goes only to the link's
//! own URL.

use crate::auth::Auth;
use crate::fault::Fault;
use crate::limits::{Limits, MAX_ERROR_BODY};
use crate::oauth::parse_challenge;
use crate::pinned::{http_client, send_fault};
use crate::rpc::{Incoming, incoming};
use crate::sse::SseParser;
use reqwest::header::{self, HeaderMap, HeaderName, HeaderValue};
use reqwest::{Response, StatusCode};
use serde_json::Value;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

/// The header a legacy server names its session with.
pub(crate) const SESSION_ID: &str = "mcp-session-id";
/// Longest session id kept.
const MAX_SESSION_ID: usize = 1024;

/// One link's way to its server. Cheap to clone: the clones share their connections.
#[derive(Clone)]
pub(crate) struct Transport {
    http: reqwest::Client,
    url: Arc<str>,
    max_body: usize,
    stream: Duration,
    auth: Auth,
}

/// A `2xx` reply, its body not yet read.
pub(crate) struct Reply {
    /// The `Mcp-Session-Id` it carried.
    pub(crate) session: Option<String>,
    response: Response,
    max_body: usize,
    stream: Duration,
}

impl Transport {
    /// The transport to `url`, judging every address it connects to against `confirmed`,
    /// each request authenticated by `auth`.
    pub(crate) fn new(
        url: &str,
        confirmed: Option<IpAddr>,
        limits: &Limits,
        auth: Auth,
    ) -> Result<Self, Fault> {
        Ok(Self {
            http: http_client(confirmed, limits)?,
            url: url.into(),
            max_body: limits.max_body,
            stream: limits.stream,
            auth,
        })
    }

    /// POSTs `message` with the era's `headers`. A reply that is not `2xx` is a [`Fault`].
    ///
    /// For an OAuth link, a `401` to the token sent renews it once and sends the request once
    /// more (the server did not act on a request it refused); a `403 insufficient_scope`
    /// records the scopes it named for the next sign-in. Nothing else is sent again.
    pub(crate) async fn post(&self, message: &Value, headers: HeaderMap) -> Result<Reply, Fault> {
        let mut first = headers.clone();
        let sent = self.auth.add_to(&mut first).await?;
        let refused = match (self.post_once(message, first).await, sent) {
            (Err(Fault::SignIn(words, challenge)), Some(token)) => (words, challenge, token),
            (other, _) => return other,
        };
        let (words, challenge, token) = refused;
        if let Some(scope) = challenge.as_ref().filter(|c| c.insufficient_scope) {
            self.auth.want_scopes(scope).await;
            return Err(Fault::SignIn(words, challenge));
        }
        self.auth.renew_after(&token).await?;
        let mut again = headers;
        self.auth.add_to(&mut again).await?;
        self.post_once(message, again).await
    }

    async fn post_once(&self, message: &Value, headers: HeaderMap) -> Result<Reply, Fault> {
        let request = self
            .http
            .post(&*self.url)
            .headers(headers)
            .header(header::ACCEPT, "application/json, text/event-stream")
            .header(header::CONTENT_TYPE, "application/json")
            .body(message.to_string());
        let response = request.send().await.map_err(|e| send_fault(&e))?;
        let response = check_status(response).await?;
        let session = session_of(response.headers())?;
        Ok(Reply {
            session,
            response,
            max_body: self.max_body,
            stream: self.stream,
        })
    }

    /// Sends `DELETE` with `headers` (a legacy session's end). A `405` is fine.
    pub(crate) async fn delete(&self, mut headers: HeaderMap) -> Result<(), Fault> {
        self.auth.add_to(&mut headers).await?;
        let response = self
            .http
            .delete(&*self.url)
            .headers(headers)
            .send()
            .await
            .map_err(|e| send_fault(&e))?;
        if response.status() == StatusCode::METHOD_NOT_ALLOWED {
            return Ok(());
        }
        check_status(response).await.map(drop)
    }
}

/// Turns a reply that is not `2xx` into its fault, quoting the server.
async fn check_status(response: Response) -> Result<Response, Fault> {
    let status = response.status();
    if status.is_success() {
        return Ok(response);
    }
    if status.is_redirection() {
        let location = response
            .headers()
            .get(header::LOCATION)
            .map(|l| String::from_utf8_lossy(l.as_bytes()).into_owned());
        return Err(Fault::Redirect {
            status: status.as_u16(),
            location,
        });
    }
    let header = response
        .headers()
        .get(header::WWW_AUTHENTICATE)
        .map(|c| String::from_utf8_lossy(c.as_bytes()).into_owned());
    let challenge = header.as_deref().and_then(parse_challenge);
    if status == StatusCode::UNAUTHORIZED {
        return Err(Fault::SignIn(
            "the server asks for a sign-in (401)".into(),
            Some(Box::new(challenge.unwrap_or_default())),
        ));
    }
    if status == StatusCode::FORBIDDEN && header.is_some_and(|c| c.contains("insufficient_scope")) {
        let mut challenge = challenge.unwrap_or_default();
        challenge.insufficient_scope = true;
        let words = match &challenge.scope {
            Some(scope) => format!(
                "the server needs a sign-in with more access (403): it asks for {}",
                crate::fault::server_words(scope)
            ),
            None => "the server needs a sign-in with more access (403)".into(),
        };
        return Err(Fault::SignIn(words, Some(Box::new(challenge))));
    }
    let content_type = response
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|c| String::from_utf8_lossy(c.as_bytes()).into_owned());
    let text = read_capped(response, MAX_ERROR_BODY)
        .await
        .unwrap_or_default();
    let body = serde_json::from_slice(&text).ok();
    Err(Fault::Status {
        status: status.as_u16(),
        words: String::from_utf8_lossy(&text).into_owned(),
        content_type,
        body,
    })
}

/// The session id of a reply: visible ASCII, at most [`MAX_SESSION_ID`] bytes, as the spec
/// requires; anything else is not kept and fails the request.
fn session_of(headers: &HeaderMap) -> Result<Option<String>, Fault> {
    let Some(value) = headers.get(SESSION_ID) else {
        return Ok(None);
    };
    let bytes = value.as_bytes();
    if bytes.is_empty() || bytes.len() > MAX_SESSION_ID || !bytes.iter().all(u8::is_ascii_graphic) {
        return Err(Fault::Invalid("its session id is not visible ASCII".into()));
    }
    Ok(Some(String::from_utf8_lossy(bytes).into_owned()))
}

/// The body, failing past `max` bytes.
pub(crate) async fn read_capped(response: Response, max: usize) -> Result<Vec<u8>, Fault> {
    Ok(papote_oauth::pinned::read_capped(response, max).await?)
}

/// A header the caller adds; a name or value that cannot be a header fails the request.
pub(crate) fn add_header(headers: &mut HeaderMap, name: &str, value: &str) -> Result<(), Fault> {
    let cannot = || Fault::Invalid(format!("{name} cannot be sent as a header"));
    let value = HeaderValue::from_str(value).map_err(|_| cannot())?;
    let name = HeaderName::from_bytes(name.as_bytes()).map_err(|_| cannot())?;
    headers.insert(name, value);
    Ok(())
}

impl Reply {
    /// Reads until the response to request `id`: its `result`, or its error as
    /// [`Fault::Rpc`]. Every other message the server sends on the way is handed to `heard`.
    pub(crate) async fn response(
        self,
        id: u64,
        heard: &mut (dyn FnMut(Value) + Send),
    ) -> Result<Value, Fault> {
        let kind = self
            .response
            .headers()
            .get(header::CONTENT_TYPE)
            .map(|t| String::from_utf8_lossy(t.as_bytes()).to_ascii_lowercase())
            .unwrap_or_default();
        if kind.starts_with("text/event-stream") {
            return self.read_stream(id, heard).await;
        }
        if !kind.starts_with("application/json") {
            return Err(Fault::Invalid(format!(
                "a reply of type {:?}",
                crate::fault::server_words(&kind)
            )));
        }
        let body = read_capped(self.response, self.max_body).await?;
        let message: Value = serde_json::from_slice(&body)
            .map_err(|_| Fault::Invalid("a reply that is not JSON".into()))?;
        let messages = match message {
            Value::Array(batch) => batch,
            one => vec![one],
        };
        for message in messages {
            if let Some(answer) = answer_to(id, &message, heard) {
                return answer;
            }
        }
        Err(Fault::Invalid("no answer to the request".into()))
    }

    /// [`Reply::read_events`] within the stream's overall deadline.
    async fn read_stream(
        self,
        id: u64,
        heard: &mut (dyn FnMut(Value) + Send),
    ) -> Result<Value, Fault> {
        let limit = self.stream;
        tokio::time::timeout(limit, self.read_events(id, heard))
            .await
            .unwrap_or(Err(Fault::Timeout(limit)))
    }

    async fn read_events(
        mut self,
        id: u64,
        heard: &mut (dyn FnMut(Value) + Send),
    ) -> Result<Value, Fault> {
        let mut parser = SseParser::new(self.max_body);
        let mut events = Vec::new();
        while let Some(chunk) = self.response.chunk().await.map_err(|e| send_fault(&e))? {
            parser
                .feed(&chunk, &mut events)
                .map_err(|_| Fault::TooLarge(self.max_body))?;
            for data in events.drain(..) {
                let message: Value = serde_json::from_str(&data)
                    .map_err(|_| Fault::Invalid("an event that is not JSON".into()))?;
                if let Some(answer) = answer_to(id, &message, heard) {
                    return answer;
                }
            }
        }
        Err(Fault::Invalid("the stream ended before the answer".into()))
    }
}

/// The answer to `id` when `message` is it; any other message goes to `heard`.
fn answer_to(
    id: u64,
    message: &Value,
    heard: &mut (dyn FnMut(Value) + Send),
) -> Option<Result<Value, Fault>> {
    match incoming(message) {
        Incoming::Response {
            id: Some(answered),
            outcome,
        } if answered == id => Some(outcome.map_err(Fault::Rpc)),
        Incoming::Response { .. } | Incoming::Other => None,
        Incoming::Request { .. } | Incoming::Notification { .. } => {
            heard(message.clone());
            None
        }
    }
}
