//! One WebSocket connection: the handshake checks, `hello` first, then each request in a task
//! of its own, so a slow one (a plugin call, a restart, a `sub` loading from the store) never
//! delays the next; replies go out in any order. Three kinds run in order among themselves,
//! each in a lane of its own (one task): `sub` and `unsub`, so an `unsub` never overtakes its `sub`;
//! `plugin.viewOpened` and `plugin.viewClosed`, so a close never overtakes its open (the open
//! awaits the store, the close does not: overtaken, the close found nothing, and the open then
//! held its plugin from the idle stop until the connection ended), and `pty.attach` after them,
//! so a widget may attach as soon as it has sent its view's open; `screencast.mouse`, `.key`
//! and `.text`, the person's input to a page, which must reach it in the order sent. A
//! terminal stream's `pty.input`, `.resize` and `.hold` run in a lane of that stream
//! ([`crate::stream_lanes`]). `sub` sends its reply before the topic's next patch: the hub
//! orders both under its lock. A connection holds at most [`MAX_QUEUED`] requests in each lane
//! and [`MAX_IN_FLIGHT`] tasks; past either, its socket is not read until one ends, so a client
//! that sends faster than the server answers waits (TCP's own backpressure) rather than growing
//! the server's memory without end. Every request is still answered.

use crate::hub::{ConnId, Outbox};
use crate::methods::App;
use crate::outbox::OUTBOX_CAPACITY;
use crate::rpc::{HelloParams, HelloResult, Request, RpcError, codes, response};
use crate::seats::Seat;
use crate::sessions::SessionWatch;
use crate::stream_lanes::StreamLanes;
use futures_util::{SinkExt, StreamExt};
use papote_core::API_VERSION;
use serde_json::Value;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::sync::Notify;
use tokio::sync::mpsc::{Sender, channel};
use tokio::task::JoinSet;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode;

/// How long a connection has, in all, to get through everything before its WebSocket handshake
/// has passed: TLS, the request head, a body, the answer's write. One deadline for the lot, not
/// one per step: a client that is slow at each step still cannot hold its seat for long.
pub const PRE_AUTH_DEADLINE: Duration = Duration::from_secs(15);

/// How long the request head has to arrive whole, from the accept (the end of the TLS handshake
/// on a TLS port). Shorter than the whole: an idle socket gives its seat back in seconds.
pub const HEAD_DEADLINE: Duration = Duration::from_secs(3);

/// How long the TLS handshake has, from the accept.
pub const TLS_DEADLINE: Duration = Duration::from_secs(5);

/// How many connections may be between accept and a passed handshake (which checks the token)
/// at once. Past it the oldest one that has not sent a whole request head is closed for the
/// newcomer; the newcomer is dropped only when there is none.
pub const MAX_UNAUTHENTICATED: usize = 256;

/// How many of them one client address may hold in a remote backend (an IPv4 address, an IPv6
/// /56 is one).
pub const MAX_UNAUTHENTICATED_PER_IP: usize = 8;

/// Most requests one lane of a connection holds waiting their turn; past it the socket is not
/// read until the lane takes one.
pub const MAX_QUEUED: usize = 1024;

/// Most tasks one connection runs at once: its requests in flight, its lanes and its streams'.
/// Past it the socket is not read until one ends.
pub const MAX_IN_FLIGHT: usize = 1024;

/// Serves one WebSocket, its handshake passed (see [`crate::front`]), until it closes. `seat`
/// is one of the [`MAX_UNAUTHENTICATED`] and is given back here.
pub async fn serve<S>(
    app: Arc<App>,
    ws: WebSocketStream<S>,
    conn: ConnId,
    seat: Seat,
    session: Option<SessionWatch>,
) where
    S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
{
    drop(seat);
    let (sink, mut source) = ws.split();
    let (outbox, outgoing) = Outbox::new(OUTBOX_CAPACITY);
    let closing = Arc::new(Notify::new());
    let writer = tokio::spawn(write_out(sink, outgoing, closing.clone()));
    // A socket opened with the access key has no session: it never ends this way.
    let session_ended = async {
        match session {
            Some(watch) => watch.ended().await,
            None => std::future::pending().await,
        }
    };
    tokio::pin!(session_ended);

    let mut greeted = false;
    let mut requests = JoinSet::new();
    let lanes = Lanes {
        subs: in_order(&mut requests, &app, conn, &outbox),
        views: in_order(&mut requests, &app, conn, &outbox),
        input: in_order(&mut requests, &app, conn, &outbox),
    };
    let streams = StreamLanes::new(&app, conn, &outbox);
    loop {
        let message = tokio::select! {
            next = source.next() => match next {
                Some(Ok(message)) => message,
                _ => break,
            },
            // The client stopped reading: close rather than queue without end.
            () = outbox.overflowed() => {
                eprintln!("papote-server: connection {conn} closed: its client stopped reading");
                writer.abort();
                break;
            }
            // Signed out, or past its twelve hours: close with a policy violation.
            () = &mut session_ended => {
                session_over(conn, &closing, &mut requests);
                break;
            }
        };
        let text = match message {
            Message::Text(t) => t,
            Message::Close(_) => break,
            _ => continue, // Pings are answered by tungstenite; binary is not used.
        };
        let req = match parse_request(text.as_str()) {
            Ok(req) => req,
            Err(e) => {
                let _ = outbox.send(response(&Value::Null, Err(e)));
                continue;
            }
        };
        if let Some(outcome) = before_lanes(&app, conn, &outbox, &req, &mut greeted) {
            let _ = outbox.send(response(&req.id, outcome));
            continue;
        }
        match lanes.of(&req.method) {
            Some(lane) => {
                // A lane whose task has ended (the connection closing) drops it. A full lane
                // makes this wait: the end of the session is not left waiting behind it.
                if unless_ended(lane.send(req), &mut session_ended)
                    .await
                    .is_none()
                {
                    session_over(conn, &closing, &mut requests);
                    break;
                }
            }
            None => {
                if unless_ended(make_room(&mut requests), &mut session_ended)
                    .await
                    .is_none()
                {
                    session_over(conn, &closing, &mut requests);
                    break;
                }
                let Some(req) = streams.send(&mut requests, req) else {
                    continue;
                };
                // Its own task: a slow request never holds up the next. Replies go out in any
                // order; the shell pairs them by id.
                let (app, outbox) = (app.clone(), outbox.clone());
                requests.spawn(async move { answer(&app, conn, &outbox, &req).await });
            }
        }
    }
    drop((lanes, streams));
    // Its open plugin views close with it, so their plugins may stop idle again: at once, not
    // after the requests in flight, which may run for minutes (a tool call, a plugin's start).
    app.plugins.release_views(conn);
    // Its file watches end with it.
    app.watches.release(conn);
    // Its streams stop at once: no frame is drawn for a closed connection.
    app.screencasts.release(conn);
    // Its terminal streams too, giving their seats up (the hold, flow control).
    app.pty.release(conn);
    // What it declared in the tray ends with it: no spinner outlives its window.
    app.release_background(conn);
    // Let the requests in flight finish (each is bounded by its own timeouts), so that a `sub`
    // that attaches late is detached below and nothing keeps the outbox open.
    while let Some(done) = requests.join_next().await {
        log_panic(done);
    }
    app.hub.detach_all(conn);
    app.push.release(conn); // its device's `push.front` ends with it
    // Again: a `screencast.start` that was in flight above has started since.
    app.screencasts.release(conn);
    // Again: a `pty.attach` in flight above has attached since.
    app.pty.release(conn);
    // Again: a `plugin.viewOpened` that was in flight above has opened its view since.
    app.plugins.release_views(conn);
    // Again: an `fs.watch` in flight above has started since.
    app.watches.release(conn);
    // Again: a `background.begin` in flight above has begun since.
    app.release_background(conn);
    drop(outbox);
    let _ = writer.await;
}

/// Writes the outbox's texts to the socket until either ends, then closes it. `closing` ends it
/// at once with a close frame (policy violation): the session of the socket is over.
async fn write_out(
    mut sink: impl futures_util::Sink<Message> + Unpin,
    mut outgoing: tokio::sync::mpsc::Receiver<String>,
    closing: Arc<Notify>,
) {
    loop {
        // `biased`: the close comes first, so replies still queued never delay it.
        tokio::select! {
            biased;
            () = closing.notified() => {
                let frame = CloseFrame { code: CloseCode::Policy, reason: "session ended".into() };
                let _ = sink.send(Message::Close(Some(frame))).await;
                break;
            }
            next = outgoing.recv() => {
                let Some(text) = next else { break };
                if sink.send(Message::Text(text.into())).await.is_err() {
                    break;
                }
            }
        }
    }
    let _ = sink.close().await;
}

/// A request read from `text`; text that is JSON but not a request is `-32600`, text that is
/// not JSON `-32700`.
fn parse_request(text: &str) -> Result<Request, RpcError> {
    serde_json::from_str(text).map_err(|e| {
        let code = match serde_json::from_str::<Value>(text) {
            Ok(_) => codes::INVALID_REQUEST,
            Err(_) => codes::PARSE,
        };
        RpcError::new(code, e.to_string())
    })
}

/// The reply to a request answered before any lane: a `jsonrpc` that is not `"2.0"`,
/// `hello` (which, accepted, joins the connection to the hub and sets `greeted`), or any
/// request before it. `None` for a request of a greeted connection, which a lane answers.
fn before_lanes(
    app: &App,
    conn: ConnId,
    outbox: &Outbox,
    req: &Request,
    greeted: &mut bool,
) -> Option<Result<Value, RpcError>> {
    if req.jsonrpc != "2.0" {
        let wrong = RpcError::new(codes::INVALID_REQUEST, "jsonrpc must be \"2.0\"");
        return Some(Err(wrong));
    }
    if req.method == "hello" {
        let result = hello(req);
        if result.is_ok() {
            // From now on it gets what reaches every connection (the bell).
            app.hub.join(conn, outbox);
            *greeted = true;
        }
        return Some(result);
    }
    (!*greeted).then(|| Err(RpcError::new(codes::HELLO, "send hello first")))
}

/// The three lanes of a connection: the requests that run in order among themselves.
struct Lanes {
    subs: Sender<Request>,
    views: Sender<Request>,
    input: Sender<Request>,
}

impl Lanes {
    /// The lane `method` runs in, or `None` for one that runs in a task of its own.
    fn of(&self, method: &str) -> Option<&Sender<Request>> {
        match method {
            // In order among themselves, so an `unsub` never overtakes its `sub`.
            "sub" | "unsub" => Some(&self.subs),
            // An attach is checked against the views open: never before the open sent first.
            "plugin.viewOpened" | "plugin.viewClosed" | "pty.attach" => Some(&self.views),
            // A key up never overtakes its key down.
            "screencast.mouse" | "screencast.key" | "screencast.text" => Some(&self.input),
            _ => None,
        }
    }
}

/// A lane: a task that answers the requests sent to it one after another, in the order sent;
/// it ends when the sender is dropped.
fn in_order(
    requests: &mut JoinSet<()>,
    app: &Arc<App>,
    conn: ConnId,
    outbox: &Outbox,
) -> Sender<Request> {
    let (lane, mut queued) = channel::<Request>(MAX_QUEUED);
    let (app, outbox) = (app.clone(), outbox.clone());
    requests.spawn(async move {
        while let Some(req) = queued.recv().await {
            answer(&app, conn, &outbox, &req).await;
        }
    });
    lane
}

/// Runs one request after `hello` and sends its reply (`sub` sends its own).
pub(crate) async fn answer(app: &App, conn: ConnId, outbox: &Outbox, req: &Request) {
    if let Some(outcome) = app.call(conn, outbox, req).await {
        let _ = outbox.send(response(&req.id, outcome));
    }
}

/// Collects the finished tasks and, while [`MAX_IN_FLIGHT`] still run, waits for one to end.
async fn make_room(requests: &mut JoinSet<()>) {
    reap(requests);
    while requests.len() >= MAX_IN_FLIGHT {
        match requests.join_next().await {
            Some(done) => log_panic(done),
            None => break,
        }
    }
}

/// Collects the requests that finished, so the set does not grow with the connection's life.
fn reap(requests: &mut JoinSet<()>) {
    while let Some(done) = requests.try_join_next() {
        log_panic(done);
    }
}

/// What `wait` gives, or `None` when the session ended first (the end wins when both are ready).
async fn unless_ended<T>(
    wait: impl std::future::Future<Output = T>,
    ended: &mut (impl std::future::Future<Output = ()> + Unpin),
) -> Option<T> {
    tokio::select! {
        biased;
        () = ended => None,
        out = wait => Some(out),
    }
}

/// Logs the end of the socket's session and closes it.
fn session_over(conn: ConnId, closing: &Notify, requests: &mut JoinSet<()>) {
    eprintln!("papote-server: connection {conn} closed: its session ended");
    end_session(closing, requests);
}

/// The session of the socket is over: the writer closes it with a close frame, and the requests
/// still in flight are aborted (nobody can read their replies, and one that runs for minutes must
/// not keep the connection's state alive).
pub(crate) fn end_session(closing: &Notify, requests: &mut JoinSet<()>) {
    closing.notify_one();
    requests.abort_all();
}

fn log_panic(done: Result<(), tokio::task::JoinError>) {
    // An aborted request (the session ended) is not a failure.
    if let Err(e) = done
        && !e.is_cancelled()
    {
        eprintln!("papote-server: a request failed without a reply: {e}");
    }
}

fn hello(req: &Request) -> Result<Value, RpcError> {
    let ours = HelloResult {
        api: API_VERSION,
        server: crate::PAPOTE_VERSION.to_owned(),
        host: host_name(),
    };
    let theirs: HelloParams = serde_json::from_value(req.params.clone())
        .map_err(|e| RpcError::new(codes::INVALID_PARAMS, e.to_string()))?;
    let ours_value =
        serde_json::to_value(&ours).map_err(|e| RpcError::new(codes::INTERNAL, e.to_string()))?;
    if theirs.api != API_VERSION {
        return Err(RpcError {
            code: codes::HELLO,
            message: format!(
                "api mismatch: the shell speaks {}, the server {}",
                theirs.api, API_VERSION
            ),
            data: Some(ours_value),
        });
    }
    Ok(ours_value)
}

/// The machine's host name for `hello`: `gethostname(2)` on Unix, the computer's DNS host
/// name (`GetComputerNameExW`) on Windows. `None` when it is empty or not valid Unicode.
fn host_name() -> Option<String> {
    gethostname::gethostname()
        .into_string()
        .ok()
        .filter(|name| !name.trim().is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_full_connection_waits_for_a_task_to_end_before_the_next() {
        let mut requests = JoinSet::new();
        for _ in 0..MAX_IN_FLIGHT - 1 {
            requests.spawn(std::future::pending::<()>());
        }
        let (end, ended) = tokio::sync::oneshot::channel::<()>();
        requests.spawn(async move {
            let _ = ended.await;
        });
        let waiting = tokio::time::timeout(Duration::from_millis(100), make_room(&mut requests));
        assert!(waiting.await.is_err(), "no room while every task runs");
        let _ = end.send(());
        make_room(&mut requests).await;
        assert_eq!(requests.len(), MAX_IN_FLIGHT - 1);
        requests.abort_all();
    }

    /// Sets a flag when it is dropped: seen by the test when its task is aborted.
    struct Dropped(Arc<std::sync::atomic::AtomicBool>);

    impl Drop for Dropped {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[tokio::test]
    async fn a_session_that_ends_aborts_the_requests_in_flight_and_closes_the_socket() {
        let mut requests = JoinSet::new();
        let dropped = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let held = Dropped(dropped.clone());
        requests.spawn(async move {
            let _held = held;
            std::future::pending::<()>().await;
        });
        // Let the task start, so the abort cancels a running one.
        tokio::task::yield_now().await;
        let closing = Notify::new();
        end_session(&closing, &mut requests);
        let done = requests.join_next().await.unwrap();
        assert!(done.unwrap_err().is_cancelled());
        assert!(dropped.load(std::sync::atomic::Ordering::SeqCst));
        // The close was asked for: it is there to be taken at once.
        closing.notified().await;
        // And an aborted request is not logged as a failure (nothing to see here but no panic).
        log_panic(Ok(()));
    }

    #[tokio::test]
    async fn a_session_that_ends_while_the_loop_waits_for_room_is_noticed() {
        let mut requests = JoinSet::new();
        for _ in 0..MAX_IN_FLIGHT {
            requests.spawn(std::future::pending::<()>());
        }
        let (end, ended) = tokio::sync::oneshot::channel::<()>();
        let mut ended = Box::pin(async move {
            let _ = ended.await;
        });
        let waiting = unless_ended(make_room(&mut requests), &mut ended);
        let (waited, _) = tokio::join!(waiting, async {
            let _ = end.send(());
        });
        assert!(
            waited.is_none(),
            "the end of the session cut the wait short"
        );
        requests.abort_all();
    }

    #[tokio::test]
    async fn a_session_that_ends_while_a_lane_is_full_is_noticed() {
        let (lane, _queued) = tokio::sync::mpsc::channel::<u8>(1);
        lane.send(0).await.unwrap();
        let (end, ended) = tokio::sync::oneshot::channel::<()>();
        let mut ended = Box::pin(async move {
            let _ = ended.await;
        });
        let (sent, _) = tokio::join!(unless_ended(lane.send(1), &mut ended), async {
            let _ = end.send(());
        });
        assert!(sent.is_none());
        // A wait that is over before the session is gives its answer.
        let mut never = Box::pin(std::future::pending::<()>());
        assert_eq!(unless_ended(async { 7 }, &mut never).await, Some(7));
    }

    #[tokio::test]
    async fn the_writer_closes_before_it_sends_the_replies_still_queued() {
        let (outbox, outgoing) = tokio::sync::mpsc::channel(8);
        for n in 0..5 {
            outbox.send(format!("reply {n}")).await.unwrap();
        }
        let closing = Arc::new(Notify::new());
        closing.notify_one();
        let mut sent: Vec<Message> = Vec::new();
        write_out(&mut sent, outgoing, closing).await;
        assert_eq!(sent.len(), 1, "only the close frame: {sent:?}");
        assert!(matches!(sent[0], Message::Close(Some(_))));
    }
}
