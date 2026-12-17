//! Papote's tools for Gemini CLI: a loopback MCP server, streamable HTTP, JSON replies only. One
//! listener on `127.0.0.1`, a port the OS chooses, started on the first segment; one route per
//! live segment, `/mcp/<run id>`, with its own bearer credential.
//!
//! Gemini CLI sends no id of its own with a call (Claude Code's `_meta` has one), so a call is
//! matched to the stream by order: the oldest `tool_use` the stream announced and no call has
//! claimed, with the same tool and the same arguments, else the oldest with the same tool. The
//! call is then handed to the engine, which runs it through its gates. The CLI is told to wait
//! a day for a call ([`crate::command::MCP_TIMEOUT_MS`]), so a long call needs no progress.

use crate::segment::Item;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use papote_core::ids::ToolCallId;
use papote_core::outside::{ToolAnswer, ToolReply, ToolRequest};
use papote_core::provider::ToolSpec;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{Notify, mpsc, oneshot, watch};

/// The largest request body read.
const MAX_BODY: usize = 4 * 1024 * 1024;

/// How long a call waits for its `tool_use` to be read from the stream.
const SEEN_WAIT: Duration = Duration::from_secs(5);

/// The pause after a failed `accept`, before the next.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

/// The protocol version answered when the client names none this server supports.
const PROTOCOL: &str = "2025-06-18";

/// The versions the server speaks; a request for one of them is echoed.
const SUPPORTED: [&str; 3] = ["2024-11-05", "2025-03-26", PROTOCOL];

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// A call the stream announced: its id, Papote's name for the tool, its arguments.
struct Announced {
    id: String,
    name: String,
    input: Value,
}

/// The calls a segment's stream announced and no call has claimed yet.
#[derive(Default)]
pub(crate) struct Seen {
    calls: Mutex<VecDeque<Announced>>,
    added: Notify,
}

impl Seen {
    /// Records an announced call and wakes the calls waiting for one.
    pub fn add(&self, id: &str, name: &str, input: &Value) {
        lock(&self.calls).push_back(Announced {
            id: id.to_owned(),
            name: name.to_owned(),
            input: input.clone(),
        });
        self.added.notify_waiters();
    }

    /// Takes the announced call `name` with `input` stands for ([`Self::take`]), waiting up to
    /// `limit` for it to be announced.
    async fn claim(&self, name: &str, input: &Value, limit: Duration) -> Option<String> {
        let waiting = async {
            loop {
                let notified = self.added.notified();
                if let Some(id) = self.take(name, input) {
                    return id;
                }
                notified.await;
            }
        };
        tokio::time::timeout(limit, waiting).await.ok()
    }

    /// The oldest unclaimed call of `name` with the same arguments, else the oldest of `name`.
    pub(crate) fn take(&self, name: &str, input: &Value) -> Option<String> {
        let mut calls = lock(&self.calls);
        let same = |a: &Announced| a.name == name && same_input(&a.input, input);
        let at = calls
            .iter()
            .position(same)
            .or_else(|| calls.iter().position(|a| a.name == name))?;
        calls.remove(at).map(|a| a.id)
    }
}

/// Arguments compare as JSON; no arguments and an empty object are the same.
fn same_input(a: &Value, b: &Value) -> bool {
    let empty = |v: &Value| v.is_null() || v.as_object().is_some_and(|o| o.is_empty());
    a == b || (empty(a) && empty(b))
}

/// One live segment's route.
pub(crate) struct Route {
    credential: String,
    tools: Vec<ToolSpec>,
    events: mpsc::Sender<Item>,
    /// The calls announced on its stream.
    pub seen: Arc<Seen>,
    in_flight: AtomicUsize,
    /// Set once the segment is over, so held calls can end.
    ended: watch::Sender<bool>,
}

impl Route {
    /// Calls waiting for the engine: while one runs, the segment is not idle.
    pub fn in_flight(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }
}

/// The listener and its routes.
pub(crate) struct Endpoint {
    port: u16,
    routes: Mutex<HashMap<String, Arc<Route>>>,
}

impl Endpoint {
    /// Binds `127.0.0.1` on a port the OS chooses and serves until the process ends.
    pub async fn start() -> std::io::Result<Arc<Self>> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let endpoint = Arc::new(Self {
            port: listener.local_addr()?.port(),
            routes: Mutex::default(),
        });
        let serving = endpoint.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    tokio::time::sleep(ACCEPT_PAUSE).await;
                    continue;
                };
                let endpoint = serving.clone();
                tokio::spawn(async move {
                    let service = hyper::service::service_fn(move |req| {
                        let endpoint = endpoint.clone();
                        async move { Ok::<_, Infallible>(endpoint.handle(req).await) }
                    });
                    let conn = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service);
                    if let Err(e) = conn.await {
                        eprintln!("papote-server: gemini-cli endpoint: {e}");
                    }
                });
            }
        });
        Ok(endpoint)
    }

    /// Its port.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// Opens the route of segment `run`.
    pub fn register(
        &self,
        run: &str,
        credential: String,
        tools: Vec<ToolSpec>,
        events: mpsc::Sender<Item>,
    ) -> Arc<Route> {
        let route = Arc::new(Route {
            credential,
            tools,
            events,
            seen: Arc::default(),
            in_flight: AtomicUsize::new(0),
            ended: watch::channel(false).0,
        });
        lock(&self.routes).insert(run.to_owned(), route.clone());
        route
    }

    /// Closes the route of segment `run`, if it is still `route`; calls held on it end.
    pub fn unregister(&self, run: &str, route: &Arc<Route>) {
        let mut routes = lock(&self.routes);
        if routes.get(run).is_some_and(|r| Arc::ptr_eq(r, route)) {
            routes.remove(run);
        }
        route.ended.send_replace(true);
    }

    async fn handle(&self, req: Request<Incoming>) -> Response<Full<Bytes>> {
        // A browser page sends an `Origin`; the CLI does not.
        if req.headers().contains_key(ORIGIN) {
            return status(StatusCode::FORBIDDEN);
        }
        let host = req.headers().get(HOST).and_then(|h| h.to_str().ok());
        if host != Some(format!("127.0.0.1:{}", self.port).as_str()) {
            return status(StatusCode::FORBIDDEN);
        }
        let route = req
            .uri()
            .path()
            .strip_prefix("/mcp/")
            .and_then(|run| lock(&self.routes).get(run).cloned());
        let Some(route) = route else {
            return status(StatusCode::NOT_FOUND);
        };
        let bearer = req
            .headers()
            .get(AUTHORIZATION)
            .and_then(|h| h.to_str().ok())
            .and_then(|h| h.strip_prefix("Bearer "));
        if !bearer.is_some_and(|b| same(b, &route.credential)) {
            return status(StatusCode::UNAUTHORIZED);
        }
        // No server-sent stream of its own (GET) and no session to end (DELETE).
        if req.method() != Method::POST {
            return status(StatusCode::METHOD_NOT_ALLOWED);
        }
        let body = match Limited::new(req.into_body(), MAX_BODY).collect().await {
            Ok(b) => b.to_bytes(),
            Err(_) => return status(StatusCode::PAYLOAD_TOO_LARGE),
        };
        let Ok(mut message) = serde_json::from_slice::<Value>(&body) else {
            return reply(&json!({"jsonrpc": "2.0", "id": null,
                "error": {"code": -32700, "message": "parse error"}}));
        };
        // A notification (`notifications/initialized`) has no id and gets no answer.
        let Some(id) = message.get("id").cloned() else {
            return status(StatusCode::ACCEPTED);
        };
        let params = message
            .get_mut("params")
            .map(Value::take)
            .unwrap_or_default();
        let result = match message["method"].as_str().unwrap_or_default() {
            "initialize" => Ok(json!({
                "protocolVersion": negotiate(params["protocolVersion"].as_str()),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "papote", "version": env!("CARGO_PKG_VERSION")},
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({"tools": route.tools.iter().map(|t| json!({
                "name": t.name, "description": t.description, "inputSchema": t.input_schema,
            })).collect::<Vec<_>>()})),
            "tools/call" => Ok(call(&route, &params).await),
            _ => Err(json!({"code": -32601, "message": "method not found"})),
        };
        reply(&match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
        })
    }
}

/// The version to answer `initialize` with: the requested one if supported, else ours.
fn negotiate(requested: Option<&str>) -> &'static str {
    SUPPORTED
        .iter()
        .copied()
        .find(|v| Some(*v) == requested)
        .unwrap_or(PROTOCOL)
}

/// Runs a `tools/call` through the engine and answers its result. When the engine holds the
/// result (a card waits, the cap is reached) the call is never answered: it waits until the
/// segment is over, its process killed.
pub(crate) async fn call(route: &Route, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let input = params.get("arguments").cloned().unwrap_or(Value::Null);
    let Some(id) = route.seen.claim(name, &input, SEEN_WAIT).await else {
        return tool_error(format!("Papote never saw a call of {name} in the stream"));
    };
    let (tx, rx) = oneshot::channel();
    let request = ToolRequest {
        call_id: ToolCallId(id),
        reply: Box::new(Reply(tx)),
    };
    let mut ended = route.ended.subscribe();
    let in_flight = InFlight::new(&route.in_flight);
    let answered = if route.events.send(Item::Request(request)).await.is_ok() {
        rx.await.ok()
    } else {
        None
    };
    drop(in_flight);
    match answered {
        Some(answer) => call_result(answer),
        None => {
            let _ = ended.wait_for(|over| *over).await;
            tool_error("the run ended before this call's result was sent".into())
        }
    }
}

/// One call counted in [`Route::in_flight`] while it lives. Hyper drops a call's future when
/// the CLI closes the connection: the count goes down then too.
struct InFlight<'a>(&'a AtomicUsize);

impl<'a> InFlight<'a> {
    fn new(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Where a call's result goes: to the call waiting on the endpoint. Dropped when no one waits
/// (the segment is gone).
struct Reply(oneshot::Sender<ToolAnswer>);

impl ToolReply for Reply {
    fn send(self: Box<Self>, answer: ToolAnswer) {
        let _ = self.0.send(answer);
    }
}

/// A `tools/call` result: the text, then an MCP `image` item for each image the tool returned.
fn call_result(answer: ToolAnswer) -> Value {
    let mut content = vec![json!({"type": "text", "text": answer.content})];
    content.extend(answer.images.iter().map(|image| {
        json!({
            "type": "image",
            "data": STANDARD.encode(&image.data),
            "mimeType": image.mime.as_str(),
        })
    }));
    json!({"content": content, "isError": answer.is_error})
}

fn tool_error(text: String) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": true})
}

/// Compares two credentials in time that does not depend on where they differ.
fn same(a: &str, b: &str) -> bool {
    a.len() == b.len()
        && a.bytes()
            .zip(b.bytes())
            .fold(0u8, |acc, (x, y)| acc | (x ^ y))
            == 0
}

fn status(code: StatusCode) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(Bytes::new()));
    *r.status_mut() = code;
    r
}

fn reply(body: &Value) -> Response<Full<Bytes>> {
    let mut r = Response::new(Full::new(Bytes::from(body.to_string())));
    if let Ok(v) = "application/json".parse() {
        r.headers_mut().insert(CONTENT_TYPE, v);
    }
    r
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
