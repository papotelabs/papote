//! Papote's tools for Claude Code: a loopback MCP server, streamable HTTP (wiki: Claude Code
//! provider › The endpoint). One listener on `127.0.0.1`, a port the OS chooses, started on
//! the first segment; one route per live segment, `/mcp/<run id>`, with its own credential. A
//! call is matched to the stream by `_meta["claudecode/toolUseId"]` and handed to the engine,
//! which runs it through its gates.
//!
//! Replies are JSON, but for a `tools/call` still running after one beat whose client takes
//! progress: that one is answered as a stream of progress events, then its response
//! ([`crate::mcp_beat`]), so the client never reads a long call as a dead one. A result that
//! comes after the client gave its call up is handed over with the next one
//! ([`crate::mcp_late`]).

use crate::mcp_beat::{BEAT, Beating, Running};
use crate::mcp_late::Late;
use crate::segment::Item;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use bytes::Bytes;
use http_body_util::combinators::UnsyncBoxBody;
use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Incoming;
use hyper::header::{ACCEPT, AUTHORIZATION, CACHE_CONTROL, CONTENT_TYPE, HOST, ORIGIN};
use hyper::{Method, Request, Response, StatusCode};
use hyper_util::rt::TokioIo;
use papote_core::ids::ToolCallId;
use papote_core::outside::{ToolAnswer, ToolReply, ToolRequest};
use papote_core::provider::ToolSpec;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::convert::Infallible;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::{Notify, mpsc, oneshot, watch};

/// A reply's body: whole (JSON, or empty) or a stream of events.
type Answer = UnsyncBoxBody<Bytes, Infallible>;

/// The largest request body read.
const MAX_BODY: usize = 4 * 1024 * 1024;

/// How long a call waits for its `tool_use` to be read from the stream.
const SEEN_WAIT: Duration = Duration::from_secs(5);

/// The pause after a failed `accept`, before the next.
const ACCEPT_PAUSE: Duration = Duration::from_millis(100);

/// The protocol version answered when the client names none or one this
/// server does not support (the MCP spec's negotiation rule).
const PROTOCOL: &str = "2025-06-18";

/// The versions the server speaks; a request for one of them is echoed.
const SUPPORTED: [&str; 3] = ["2024-11-05", "2025-03-26", PROTOCOL];

/// The version to answer `initialize` with: the requested one if supported, else ours.
fn negotiate(requested: Option<&str>) -> &'static str {
    SUPPORTED
        .iter()
        .copied()
        .find(|v| Some(*v) == requested)
        .unwrap_or(PROTOCOL)
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// The tool calls a segment's stream announced, which calls wait for.
#[derive(Default)]
pub(crate) struct Seen {
    ids: Mutex<HashSet<String>>,
    added: Notify,
}

impl Seen {
    /// Records an announced call and wakes the calls waiting for it.
    pub fn add(&self, id: &str) {
        lock(&self.ids).insert(id.to_owned());
        self.added.notify_waiters();
    }

    async fn wait(&self, id: &str, limit: Duration) -> bool {
        let waiting = async {
            loop {
                let notified = self.added.notified();
                if lock(&self.ids).contains(id) {
                    return;
                }
                notified.await;
            }
        };
        tokio::time::timeout(limit, waiting).await.is_ok()
    }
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
    /// The results that came after their call was given up, for the next answered call.
    late: Arc<Late>,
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
    /// How long a call runs before its answer becomes a stream, and the time between two
    /// progress events of it ([`BEAT`]; shorter in tests).
    beat: Duration,
}

impl Endpoint {
    /// Binds `127.0.0.1` on a port the OS chooses and serves until the process ends.
    pub async fn start() -> std::io::Result<Arc<Self>> {
        Self::start_with(BEAT).await
    }

    /// [`Endpoint::start`] with its own beat.
    pub async fn start_with(beat: Duration) -> std::io::Result<Arc<Self>> {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
        let endpoint = Arc::new(Self {
            port: listener.local_addr()?.port(),
            routes: Mutex::default(),
            beat,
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
                        eprintln!("papote-server: claude-code endpoint: {e}");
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
            late: Arc::default(),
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

    async fn handle(&self, req: Request<Incoming>) -> Response<Answer> {
        // A browser page sends an `Origin`; `claude` does not.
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
            "tools/list" => Ok(json!({"tools": route.tools.iter().map(|t| json!({
                "name": t.name, "description": t.description, "inputSchema": t.input_schema,
            })).collect::<Vec<_>>()})),
            "tools/call" => return self.answer_call(route, id, params, streams).await,
            _ => Err(json!({"code": -32601, "message": "method not found"})),
        };
        reply(&match result {
            Ok(result) => json!({"jsonrpc": "2.0", "id": id, "result": result}),
            Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error}),
        })
    }

    /// Answers a `tools/call`: in JSON when its result comes within one beat, or when the
    /// client takes no progress (no `_meta.progressToken`, or no event stream accepted); else
    /// as a stream that sends a progress event per beat until the result ([`Beating`]).
    async fn answer_call(
        &self,
        route: Arc<Route>,
        id: Value,
        params: Value,
        streams: bool,
    ) -> Response<Answer> {
        let since = tokio::time::Instant::now();
        let token = params["_meta"]["progressToken"].clone();
        let name = params["name"].as_str().unwrap_or_default().to_owned();
        let mut running: Running = Box::pin(async move { call(&route, &params).await });
        let whole = |result: Value| reply(&json!({"jsonrpc": "2.0", "id": id, "result": result}));
        if !streams || !(token.is_string() || token.is_number()) {
            return whole(running.await);
        }
        match tokio::time::timeout(self.beat, &mut running).await {
            Ok(result) => whole(result),
            Err(_) => stream(Beating::new(running, self.beat, since, id, token, name)),
        }
    }
}

/// Runs a `tools/call` through the engine and answers its result. When the engine holds the
/// result (a card waits, the cap is reached) the call is never answered: it waits until the
/// segment is over, its process killed. A name the segment does not list goes to the engine
/// too: it answers a tool of the workspace that is not offered with the way to get it, and
/// any other name with `unknown tool` (wiki: Core tools and cards › A missing tool is named).
pub(crate) async fn call(route: &Route, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or_default();
    let Some(id) = params["_meta"]["claudecode/toolUseId"].as_str() else {
        return tool_error("Papote cannot match this call: it has no toolUseId".into());
    };
    if !route.seen.wait(id, SEEN_WAIT).await {
        return tool_error(format!("Papote never saw the call {id} in the stream"));
    }
    let (tx, rx) = oneshot::channel();
    let request = ToolRequest {
        call_id: ToolCallId(id.to_owned()),
        reply: Box::new(Reply {
            to: tx,
            late: route.late.clone(),
            name: name.to_owned(),
            call: id.to_owned(),
        }),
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
        Some(mut answer) => {
            if let Some(note) = route.late.note() {
                answer.content = format!(
                    "{note}\n\n[Papote] The result of this call ({name}):\n{}",
                    answer.content
                );
            }
            call_result(answer)
        }
        None => {
            let _ = ended.wait_for(|over| *over).await;
            tool_error("the run ended before this call's result was sent".into())
        }
    }
}

/// One call counted in [`Route::in_flight`] while it lives. Hyper drops a call's future when
/// `claude` closes the connection: the count goes down then too, so a later silence is not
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

/// Where a call's result goes: to the call waiting on the endpoint, else to the late results.
struct Reply {
    to: oneshot::Sender<ToolAnswer>,
    late: Arc<Late>,
    /// The tool's wire name and the call's id, to name a late result.
    name: String,
    call: String,
}

impl ToolReply for Reply {
    fn send(self: Box<Self>, answer: ToolAnswer) {
        // No one waits: the client gave the call up, or the segment is gone. Kept for the
        // segment's next answered call; forgotten with the route when there is none.
        if let Err(answer) = self.to.send(answer) {
            self.late.keep(&self.name, &self.call, &answer);
        }
    }
}

/// A `tools/call` result: the text, then an MCP `image` item for each image the tool
/// returned (the engine sends none to a model that reads no image, naming them in the text).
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

fn status(code: StatusCode) -> Response<Answer> {
    let mut r = Response::new(Full::new(Bytes::new()).boxed_unsync());
    *r.status_mut() = code;
    r
}

fn reply(body: &Value) -> Response<Answer> {
    let mut r = Response::new(Full::new(Bytes::from(body.to_string())).boxed_unsync());
    if let Ok(v) = "application/json".parse() {
        r.headers_mut().insert(CONTENT_TYPE, v);
    }
    r
}

/// A reply that is a stream of server-sent events, never cached.
fn stream(body: Beating) -> Response<Answer> {
    let mut r = Response::new(UnsyncBoxBody::new(body));
    if let Ok(v) = "text/event-stream".parse() {
        r.headers_mut().insert(CONTENT_TYPE, v);
    }
    if let Ok(v) = "no-cache".parse() {
        r.headers_mut().insert(CACHE_CONTROL, v);
    }
    r
}

#[cfg(test)]
#[path = "mcp_tests.rs"]
mod tests;
