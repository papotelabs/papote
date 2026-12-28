//! Papote's tools for an outside agent CLI: a loopback MCP server, streamable HTTP. One
//! listener on `127.0.0.1`, a port the OS chooses, started on the first segment; one route per
//! live segment, `/mcp/<run id>`, with its own bearer credential.
//!
//! The server checks the request (no `Origin`, the loopback `Host`, a known route, the bearer
//! credential, `POST`), speaks the JSON-RPC of MCP (`initialize`, `ping`, `tools/list`) and
//! hands `tools/call` to the CLI's [`Dialect`]: how a call is matched to the stream differs
//! from one CLI to the next. [`dispatch`] then sends the call to the engine, which runs it
//! through its gates.

use crate::lock;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE, HOST, ORIGIN};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use papote_core::ids::ToolCallId;
use papote_core::outside::{ToolAnswer, ToolReply, ToolRequest};
use papote_core::provider::ToolSpec;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::convert::Infallible;
use std::future::Future;
use std::ops::Deref;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{mpsc, oneshot, watch};

/// A reply's body: whole (JSON, or empty) or a stream of events.
pub type Answer = UnsyncBoxBody<Bytes, Infallible>;

/// The largest request body read.
const MAX_BODY: usize = 4 * 1024 * 1024;

/// How long a call waits for its `tool_use` to be read from the stream.
pub const SEEN_WAIT: Duration = Duration::from_secs(5);

/// The pause after a failed `accept`, before the next.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

/// The protocol version answered when the client names none or one this server does not
/// support (the MCP spec's negotiation rule).
const PROTOCOL: &str = "2025-06-18";

/// The versions the server speaks; a request for one of them is echoed.
const SUPPORTED: [&str; 3] = ["2024-11-05", "2025-03-26", PROTOCOL];

/// What differs between the CLIs that use the endpoint.
pub trait Dialect: Sized + Send + Sync + 'static {
    /// What a route holds besides the endpoint's own: the calls the stream announced, say. A
    /// route derefs to it.
    type Extra: Default + Send + Sync + 'static;
    /// What the route sends to its segment: the call's request among it.
    type Event: Send + 'static;
    /// The CLI's name in logs.
    const CLI: &'static str;

    /// The segment's event that carries a call's request to the engine.
    fn request(request: ToolRequest) -> Self::Event;

    /// The `tools/list` entries of a route that holds `extra`, for its `tools`, in their
    /// order: each tool's name, description and arguments ([`tool_entry`]) unless the CLI
    /// reads more of an entry (Claude Code, which tools to load later). Listing a tool gives
    /// no way to call it: every call goes to the engine, whatever the list said.
    fn listed(_extra: &Self::Extra, tools: &[ToolSpec]) -> Vec<Value> {
        tools.iter().map(tool_entry).collect()
    }

    /// Answers a `tools/call` of request id `id`, with its `params`; `streams` is whether the
    /// client accepts an event stream as the reply.
    fn tools_call(
        &self,
        route: Arc<Route<Self>>,
        id: Value,
        params: Value,
        streams: bool,
    ) -> impl Future<Output = Response<Answer>> + Send;
}

/// One live segment's route.
pub struct Route<D: Dialect> {
    credential: String,
    tools: Vec<ToolSpec>,
    events: mpsc::Sender<D::Event>,
    extra: D::Extra,
    in_flight: AtomicUsize,
    /// Set once the segment is over, so held calls can end.
    ended: watch::Sender<bool>,
}

impl<D: Dialect> Route<D> {
    /// Calls waiting for the engine: while one runs, the segment is not idle.
    pub fn in_flight(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }
}

impl<D: Dialect> Deref for Route<D> {
    type Target = D::Extra;

    fn deref(&self) -> &D::Extra {
        &self.extra
    }
}

/// The listener and its routes.
pub struct Endpoint<D: Dialect> {
    port: u16,
    routes: Mutex<HashMap<String, Arc<Route<D>>>>,
    /// The CLI's own part of the endpoint.
    pub dialect: D,
}

impl<D: Dialect> Endpoint<D> {
    /// Binds `127.0.0.1` on a port the OS chooses and serves until the process ends.
    pub async fn serve(dialect: D) -> std::io::Result<Arc<Self>> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let endpoint = Arc::new(Self {
            port: listener.local_addr()?.port(),
            routes: Mutex::default(),
            dialect,
        });
        let serving = endpoint.clone();
        tokio::spawn(async move {
            loop {
                let Ok((stream, _)) = listener.accept().await else {
                    // Out of sockets or handles, say: a pause, so the loop does not spin.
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
                        eprintln!("papote-server: {} endpoint: {e}", D::CLI);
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
        events: mpsc::Sender<D::Event>,
    ) -> Arc<Route<D>> {
        self.register_with(run, credential, tools, events, D::Extra::default())
    }

    /// [`Endpoint::register`], the route holding `extra`: what the CLI's side of the segment
    /// already knows when the route opens (which of `tools` Claude Code loads later).
    pub fn register_with(
        &self,
        run: &str,
        credential: String,
        tools: Vec<ToolSpec>,
        events: mpsc::Sender<D::Event>,
        extra: D::Extra,
    ) -> Arc<Route<D>> {
        let route: Arc<Route<D>> = Arc::new(Route {
            credential,
            tools,
            events,
            extra,
            in_flight: AtomicUsize::new(0),
            ended: watch::channel(false).0,
        });
        lock(&self.routes).insert(run.to_owned(), route.clone());
        route
    }

    /// Closes the route of segment `run`, if it is still `route`; calls held on it end.
    pub fn unregister(&self, run: &str, route: &Arc<Route<D>>) {
        let mut routes = lock(&self.routes);
        if routes.get(run).is_some_and(|r| Arc::ptr_eq(r, route)) {
            routes.remove(run);
        }
        route.ended.send_replace(true);
    }

    async fn handle(&self, req: Request<Incoming>) -> Response<Answer> {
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
        // The client reads a reply to a POST as JSON or as server-sent events (the MCP spec
        // has it say so); one that names no event stream gets JSON only.
        let streams = req
            .headers()
            .get_all(ACCEPT)
            .iter()
            .any(|v| v.to_str().is_ok_and(|v| v.contains("text/event-stream")));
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
            "tools/list" => Ok(json!({"tools": D::listed(&route.extra, &route.tools)})),
            "tools/call" => return self.dialect.tools_call(route, id, params, streams).await,
            _ => Err(json!({"code": -32601, "message": "method not found"})),
        };
        reply(&match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
        })
    }
}

/// A tool's entry in `tools/list`: its wire name, its description and its arguments' schema.
pub fn tool_entry(tool: &ToolSpec) -> Value {
    json!({
        "name": tool.name, "description": tool.description, "inputSchema": tool.input_schema,
    })
}

/// The version to answer `initialize` with: the requested one if supported, else ours.
fn negotiate(requested: Option<&str>) -> &'static str {
    SUPPORTED
        .iter()
        .copied()
        .find(|v| Some(*v) == requested)
        .unwrap_or(PROTOCOL)
}

/// Sends the call `id` to the engine through the route's segment and waits for its answer.
/// `reply` makes the [`ToolReply`] that takes the answer from the engine to `tx`. When the
/// engine holds the result (a card waits, the cap is reached) the call is never answered: it
/// waits until the segment is over, its process killed, and then returns the error to word.
pub async fn dispatch<D: Dialect>(
    route: &Route<D>,
    id: &str,
    reply: impl FnOnce(oneshot::Sender<ToolAnswer>) -> Box<dyn ToolReply> + Send,
) -> Result<ToolAnswer, Value> {
    let (tx, rx) = oneshot::channel();
    let request = ToolRequest {
        call_id: ToolCallId(id.to_owned()),
        reply: reply(tx),
    };
    let mut ended = route.ended.subscribe();
    let in_flight = InFlight::new(&route.in_flight);
    let answered = if route.events.send(D::request(request)).await.is_ok() {
        rx.await.ok()
    } else {
        None
    };
    drop(in_flight);
    match answered {
        Some(answer) => Ok(answer),
        None => {
            let _ = ended.wait_for(|over| *over).await;
            Err(tool_error(
                "the run ended before this call's result was sent".into(),
            ))
        }
    }
}

/// One call counted in [`Route::in_flight`] while it lives. Hyper drops a call's future when
/// the CLI closes the connection: the count goes down then too, so a later silence is not
/// read as a Papote call still running.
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

/// A `tools/call` result: the text, then an MCP `image` item for each image the tool
/// returned (the engine sends none to a model that reads no image, naming them in the text).
pub fn call_result(answer: ToolAnswer) -> Value {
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

/// A `tools/call` result that is an error saying `text`.
pub fn tool_error(text: String) -> Value {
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

/// An empty reply with `code`.
pub fn status(code: StatusCode) -> Response<Answer> {
    let mut r = Response::new(Full::new(Bytes::new()).boxed_unsync());
    *r.status_mut() = code;
    r
}

/// A reply whose body is the JSON `body`.
pub fn reply(body: &Value) -> Response<Answer> {
    let mut r = Response::new(Full::new(Bytes::from(body.to_string())).boxed_unsync());
    if let Ok(v) = "application/json".parse() {
        r.headers_mut().insert(CONTENT_TYPE, v);
    }
    r
}

/// A JSON-RPC reply to request `id` carrying `result`.
pub fn result_reply(id: &Value, result: Value) -> Response<Answer> {
    reply(&json!({"jsonrpc": "2.0", "id": id, "result": result}))
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
