//! A fake MCP server on `127.0.0.1` for the tests: HTTP/1.1 with hyper, each request recorded
//! and answered by the test's handler (JSON, an SSE stream, a status, or nothing for a while).

use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full, channel::Channel};
use hyper::body::{Frame, Incoming};
use hyper::{Request, Response};
use hyper_util::rt::TokioIo;
use serde_json::Value;
use std::collections::HashMap;
use std::convert::Infallible;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// One request the server received.
#[derive(Debug, Clone)]
pub struct Seen {
    /// `POST`, `DELETE`.
    pub verb: String,
    /// The path and query asked.
    pub path: String,
    /// Its headers, names in lowercase.
    pub headers: HashMap<String, String>,
    /// Its body as JSON; `Null` when there was none (or it was a form).
    pub body: Value,
    /// Its body as text (a form's).
    pub text: String,
}

impl Seen {
    /// The JSON-RPC method, or `""`.
    pub fn method(&self) -> &str {
        self.body["method"].as_str().unwrap_or_default()
    }

    /// A field of its form body.
    pub fn form(&self, name: &str) -> Option<String> {
        url::form_urlencoded::parse(self.text.as_bytes())
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.into_owned())
    }

    /// A header's value.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).map(String::as_str)
    }
}

/// How the server answers one request.
pub enum Answer {
    /// `status` and a JSON body, with extra headers.
    Json(u16, Value, Vec<(&'static str, String)>),
    /// `200` and an SSE stream of these messages, then the stream ends.
    Sse(Vec<Value>),
    /// `200` and an SSE stream that sends nothing but comments until the client goes.
    Hang,
    /// `status`, a content type and raw bytes, with extra headers.
    Raw(u16, &'static str, Vec<u8>, Vec<(&'static str, String)>),
    /// `202`, no body.
    Accepted,
    /// The answer, after a while.
    Later(Duration, Box<Answer>),
    /// The answer, once the future (a condition the test waits on) is done.
    When(Pin<Box<dyn Future<Output = ()> + Send>>, Box<Answer>),
}

type Handler = dyn Fn(&Seen) -> Answer + Send + Sync;

/// The running server; stopped when dropped.
pub struct FakeServer {
    /// `http://127.0.0.1:<port>/mcp`.
    pub url: String,
    /// The port.
    pub port: u16,
    seen: Arc<Mutex<Vec<Seen>>>,
    busy: Arc<AtomicUsize>,
    most_busy: Arc<AtomicUsize>,
    task: JoinHandle<()>,
}

impl Drop for FakeServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FakeServer {
    /// Starts a server answering with `handler`.
    pub async fn start(handler: impl Fn(&Seen) -> Answer + Send + Sync + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();
        let handler: Arc<Handler> = Arc::new(handler);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let busy = Arc::new(AtomicUsize::new(0));
        let most_busy = Arc::new(AtomicUsize::new(0));
        let shared = (seen.clone(), busy.clone(), most_busy.clone());
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let (handler, shared) = (handler.clone(), shared.clone());
                tokio::spawn(async move {
                    let service = hyper::service::service_fn(move |request| {
                        serve(request, handler.clone(), shared.clone())
                    });
                    let _ = hyper::server::conn::http1::Builder::new()
                        .serve_connection(TokioIo::new(stream), service)
                        .await;
                });
            }
        });
        Self {
            url: format!("http://127.0.0.1:{port}/mcp"),
            port,
            seen,
            busy,
            most_busy,
            task,
        }
    }

    /// The requests received so far, in order.
    pub fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    /// The JSON-RPC methods received so far, in order.
    pub fn methods(&self) -> Vec<String> {
        self.seen().iter().map(|s| s.method().to_owned()).collect()
    }

    /// The most requests answered at once.
    pub fn most_busy(&self) -> usize {
        self.most_busy.load(Ordering::SeqCst)
    }

    /// Waits up to two seconds for a request `found` accepts.
    pub async fn wait_for(&self, found: impl Fn(&Seen) -> bool) -> Option<Seen> {
        for _ in 0..200 {
            if let Some(s) = self.seen().into_iter().find(|s| found(s)) {
                return Some(s);
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
        None
    }

    /// No request is in progress.
    pub fn idle(&self) -> bool {
        self.busy.load(Ordering::SeqCst) == 0
    }
}

type Shared = (Arc<Mutex<Vec<Seen>>>, Arc<AtomicUsize>, Arc<AtomicUsize>);
type Body = BoxBody<Bytes, Infallible>;

async fn serve(
    request: Request<Incoming>,
    handler: Arc<Handler>,
    (seen, busy, most_busy): Shared,
) -> Result<Response<Body>, Infallible> {
    let verb = request.method().to_string();
    let path = request.uri().to_string();
    let headers = request
        .headers()
        .iter()
        .map(|(k, v)| (k.as_str().to_owned(), v.to_str().unwrap_or("").to_owned()))
        .collect();
    let bytes = request.into_body().collect().await.unwrap().to_bytes();
    let body = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    let request = Seen {
        verb,
        path,
        headers,
        body,
        text: String::from_utf8_lossy(&bytes).into_owned(),
    };
    seen.lock().unwrap().push(request.clone());
    let now = busy.fetch_add(1, Ordering::SeqCst) + 1;
    most_busy.fetch_max(now, Ordering::SeqCst);
    let mut next = handler(&request);
    let answer = loop {
        next = match next {
            Answer::Later(wait, then) => {
                tokio::time::sleep(wait).await;
                *then
            }
            Answer::When(condition, then) => {
                condition.await;
                *then
            }
            ready => break ready,
        };
    };
    busy.fetch_sub(1, Ordering::SeqCst);
    Ok(respond(answer))
}

fn respond(answer: Answer) -> Response<Body> {
    let full = |b: Vec<u8>| Full::new(Bytes::from(b)).boxed();
    let (status, kind, body, extra): (u16, &str, Body, Vec<_>) = match answer {
        Answer::Json(status, value, extra) => {
            let bytes = value.to_string().into_bytes();
            (status, "application/json", full(bytes), extra)
        }
        Answer::Raw(status, kind, bytes, extra) => (status, kind, full(bytes), extra),
        Answer::Accepted => (202, "", full(Vec::new()), Vec::new()),
        Answer::Sse(messages) => {
            let text: String = messages.iter().map(|m| format!("data: {m}\n\n")).collect();
            (
                200,
                "text/event-stream",
                full(text.into_bytes()),
                Vec::new(),
            )
        }
        Answer::Hang => (200, "text/event-stream", hanging(), Vec::new()),
        Answer::Later(..) | Answer::When(..) => (500, "", full(Vec::new()), Vec::new()),
    };
    let mut response = Response::builder().status(status);
    if !kind.is_empty() {
        response = response.header("content-type", kind);
    }
    for (name, value) in extra {
        response = response.header(name, value);
    }
    response.body(body).unwrap()
}

/// A stream that sends a comment every 50 ms until the client closes it.
fn hanging() -> Body {
    let (mut sender, body) = Channel::<Bytes, Infallible>::new(1);
    tokio::spawn(async move {
        while sender
            .send(Frame::data(Bytes::from_static(b": waiting\n\n")))
            .await
            .is_ok()
        {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    });
    body.boxed()
}
