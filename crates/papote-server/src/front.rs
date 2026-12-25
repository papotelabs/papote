//! The front door of the one port: TLS (when configured), then the request head, then either
//! the WebSocket (checked by the [`Gate`] and the rate limiter, then handed to
//! [`crate::connection`]) or plain HTTP (the session endpoint, the shell's files, else 404).
//!
//! Every refusal is answered before any socket of the server's is opened, and the limiter is
//! asked here only: a socket already open is never closed by it. A connection has one deadline
//! for all that comes before its handshake has passed ([`Limits::deadline`]), and inside it a
//! shorter one for the TLS handshake and one for the request head: an idle socket frees its seat
//! in seconds, and loses it at once to a newcomer when the seats are all taken. A big static
//! answer gives its seat back and is written under a limit of its own ([`write_limit`]).

use crate::auth::{Credential, Gate, PROTOCOL, Refusal};
use crate::connection::{
    self, HEAD_DEADLINE, MAX_UNAUTHENTICATED, MAX_UNAUTHENTICATED_PER_IP, PRE_AUTH_DEADLINE,
    TLS_DEADLINE,
};
use crate::http::{self, Head, HeadError, Policy, Replay, Response};
use crate::log_throttle::LogThrottle;
use crate::methods::App;
use crate::network::PublicOrigin;
use crate::proxy_range::ProxyRange;
use crate::rate_limit::{RateLimiter, client_ip};
use crate::seats::Seat;
use crate::session_http::{self, SESSION_PATH, SESSIONS_PATH};
use crate::static_files::{self, Lookup, ShellDir};
use crate::tls::TlsHandle;
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::time::{Instant, timeout_at};
use tokio_tungstenite::tungstenite::handshake::server::{
    ErrorResponse, Request as WsRequest, Response as WsResponse,
};
use tokio_tungstenite::tungstenite::http::{HeaderValue, header};

/// What a connection may hold before its handshake has passed.
#[derive(Debug, Clone)]
pub struct Limits {
    /// How long it has in all: TLS, the head, a body, the answer's write.
    pub deadline: Duration,
    /// How long the TLS handshake has, from the accept.
    pub tls_deadline: Duration,
    /// How long the request head has to arrive whole, from the accept (the end of the TLS
    /// handshake on a TLS port).
    pub head_deadline: Duration,
    /// How many such connections there may be at once.
    pub seats: usize,
    /// How many such connections one client address may hold at once.
    pub per_ip_seats: usize,
}

impl Limits {
    /// A remote backend: the clients are the network's.
    pub fn remote() -> Self {
        Self {
            per_ip_seats: MAX_UNAUTHENTICATED_PER_IP,
            ..Self::local()
        }
    }

    /// The local sidecar: its only peer is the person's own machine, so one address may hold
    /// them all (the overall cap still holds).
    pub fn local() -> Self {
        Self {
            deadline: PRE_AUTH_DEADLINE,
            tls_deadline: TLS_DEADLINE,
            head_deadline: HEAD_DEADLINE,
            seats: MAX_UNAUTHENTICATED,
            per_ip_seats: usize::MAX,
        }
    }
}

/// An answer longer than this is given back its seat before it is written, and its write has a
/// limit of its own ([`write_limit`]).
const BIG_ANSWER: u64 = 32 * 1024;

/// How long the write of a static answer of `len` bytes may take: 30 s and 1 s more per 16 KiB,
/// at most 5 minutes. A client that takes nothing for that long is given up on.
fn write_limit(len: u64) -> Duration {
    Duration::from_secs((30 + len / (16 * 1024)).min(5 * 60))
}

/// What the front door serves and checks.
pub struct Front {
    /// The WebSocket checks.
    pub gate: Gate,
    /// Failed sign-ins per client and overall.
    pub limiter: RateLimiter,
    /// Peers whose `X-Forwarded-For` is read: addresses and ranges.
    pub trusted: Vec<ProxyRange>,
    /// Only the trusted peers may connect (a TLS proxy in front, clear text beyond this
    /// machine): any other is closed at accept.
    pub proxy_peers_only: bool,
    /// The origin of the browser shell; with it the session endpoint exists.
    pub public_origin: Option<PublicOrigin>,
    /// The shell's files, when served.
    pub shell: Option<ShellDir>,
    /// The headers of every HTTP answer.
    pub policy: Policy,
    /// TLS, when this port speaks it.
    pub tls: Option<Arc<TlsHandle>>,
    /// What a connection may hold before its handshake has passed.
    pub limits: Limits,
    /// The log lines an outsider can make at will.
    pub logs: LogThrottle,
}

/// The `Content-Security-Policy` of every answer: the page's own origin, the socket to the
/// server (`connect`), nothing inline but styles, no framing of the page and no frames in it (a
/// page of another site is never drawn in one, here), no forms. Images and videos come from the
/// origin or inline (`data:`), never from another site: a script that ran in the page could send
/// the session out in an image address. Scripts are the origin's own: the plugins' workers (from a
/// `blob:`) are `worker-src`, and no module of a browser tab imports a `blob:` script (the shell
/// refuses page code there: `importPageModule` in shell/src/state/plugins.ts).
pub fn content_security_policy(connect: &str) -> String {
    format!(
        "default-src 'self'; connect-src 'self' {connect}; worker-src 'self' blob:; \
         frame-src 'none'; img-src 'self' data: blob:; media-src 'self' data:; \
         style-src 'self' 'unsafe-inline'; script-src 'self'; font-src 'self' data:; \
         object-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
    )
}

impl Front {
    /// Whether `ip` is one of the trusted proxies.
    pub fn is_trusted(&self, ip: IpAddr) -> bool {
        crate::rate_limit::is_trusted(ip, &self.trusted)
    }

    /// Notes a wrong credential from `ip` (never the credential): counted for the limiter, and
    /// logged (once per `what` in a period), with the start of a block said too.
    pub fn bad_credential(&self, ip: IpAddr, what: &'static str) {
        self.bad_credentials(ip, what, 1, false);
    }

    /// Like [`Front::bad_credential`] for `count` wrong credentials presented at once (each is
    /// a failure of its own; the refusal is logged once). `ip_only`: counted for the address
    /// alone, not in the global total.
    pub fn bad_credentials(&self, ip: IpAddr, what: &'static str, count: u32, ip_only: bool) {
        self.logs
            .log_from(what, ip, || format!("papote-server: refused {ip}: {what}"));
        let mut blocked = None;
        for _ in 0..count.max(1) {
            let started = if ip_only {
                self.limiter.failure_of_ip(ip)
            } else {
                self.limiter.failure(ip)
            };
            blocked = started.or(blocked);
        }
        if let Some(wait) = blocked {
            self.logs.log_from("address blocked", ip, || {
                format!(
                    "papote-server: {ip} blocked for {}s after repeated failed sign-ins",
                    wait.as_secs()
                )
            });
        }
    }

    /// Serves one accepted connection to its end. `seat` is one of the unauthenticated
    /// connections allowed at once; it is given back once the WebSocket handshake has passed or
    /// the answer is written. Everything up to then is within [`Limits::deadline`] in all.
    pub async fn serve(
        self: Arc<Self>,
        app: Arc<App>,
        stream: TcpStream,
        peer: SocketAddr,
        conn: u64,
        seat: Seat,
    ) {
        let deadline = Instant::now() + self.limits.deadline;
        match &self.tls {
            Some(handle) => {
                // The handshake has a limit of its own, inside the whole.
                let by = deadline.min(Instant::now() + self.limits.tls_deadline);
                let hello = timeout_at(by, handle.current().accept(stream));
                let hello = tokio::select! {
                    hello = hello => hello,
                    () = seat.evicted() => return,
                };
                if let Ok(Ok(tls)) = hello {
                    self.route(app, tls, peer.ip(), conn, seat, deadline).await;
                }
            }
            None => {
                self.route(app, stream, peer.ip(), conn, seat, deadline)
                    .await;
            }
        }
    }

    async fn route<S>(
        &self,
        app: Arc<App>,
        mut stream: S,
        peer: IpAddr,
        conn: u64,
        mut seat: Seat,
        deadline: Instant,
    ) where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        // The head has a short limit of its own, inside the whole, so an idle socket frees its
        // seat in seconds; and the seat may be taken from it while it has not sent a whole head.
        let head_by = deadline.min(Instant::now() + self.limits.head_deadline);
        let read = tokio::select! {
            read = timeout_at(head_by, http::read_head(&mut stream)) => read,
            () = seat.evicted() => return,
        };
        seat.head_in();
        let head = match read {
            Ok(Ok(head)) => head,
            Ok(Err(HeadError::TooLarge)) => {
                return self
                    .answer(
                        &mut stream,
                        Response::text(431, "request head too large"),
                        deadline,
                    )
                    .await;
            }
            Ok(Err(HeadError::Malformed(why))) => {
                self.logs.log_from("malformed head", peer, || {
                    format!("papote-server: refused a malformed request from {peer}: {why}")
                });
                return self
                    .answer(&mut stream, Response::text(400, "bad request"), deadline)
                    .await;
            }
            Ok(Err(HeadError::Closed)) => return,
            Err(_) => {
                self.logs.log_from("head too slow", peer, || {
                    format!("papote-server: gave up on {peer}: no request head in time")
                });
                return;
            }
        };
        // Only the right `Host` is served, by name: a page of another site that resolved to
        // this address (DNS rebinding) is refused before anything else.
        match head.single("host") {
            Ok(Some(h)) if h.eq_ignore_ascii_case(&self.gate.host) => {}
            _ => {
                self.logs.log_from("bad host", peer, || {
                    format!("papote-server: refused a request from {peer}: bad Host")
                });
                return self
                    .answer(&mut stream, Response::text(403, "bad host"), deadline)
                    .await;
            }
        }
        if head.all("transfer-encoding").next().is_some() {
            return self
                .answer(
                    &mut stream,
                    Response::text(400, "chunked bodies are not served"),
                    deadline,
                )
                .await;
        }
        let forwarded = head.all("x-forwarded-for").collect::<Vec<_>>().join(",");
        let ip = client_ip(
            peer,
            Some(forwarded.as_str()).filter(|f| !f.is_empty()),
            &self.trusted,
        );
        // Behind a trusted proxy the seat is counted per client from here on.
        if ip != peer && !seat.move_to(ip) {
            self.logs.log_from("seats of an address", ip, || {
                format!("papote-server: refused {ip}: too many connections at once")
            });
            let busy = Response::text(503, "too many connections from your address");
            return self.answer(&mut stream, busy, deadline).await;
        }
        if is_websocket(&head) {
            self.upgrade(app, stream, head, ip, conn, seat, deadline)
                .await;
            return;
        }
        let response = self.plain(&head, &mut stream, ip, deadline).await;
        if response.body_len() > BIG_ANSWER {
            // A big answer (the shell's bundle) may take longer than the whole to reach a slow
            // link: the seat goes back first, and the write has its own limit, growing with the
            // size.
            drop(seat);
            let by = Instant::now() + write_limit(response.body_len());
            self.answer(&mut stream, response, by).await;
            return;
        }
        self.answer(&mut stream, response, deadline).await;
        drop(seat);
    }

    /// The WebSocket: refused with a status, or opened and handed to the connection.
    #[allow(clippy::too_many_arguments)] // reason: one connection's whole context, each used once
    async fn upgrade<S>(
        &self,
        app: Arc<App>,
        mut stream: S,
        head: Head,
        ip: IpAddr,
        conn: u64,
        seat: Seat,
        deadline: Instant,
    ) where
        S: AsyncRead + AsyncWrite + Unpin + Send + 'static,
    {
        // Read before anything is counted: the failure that starts a block is still answered 401.
        let door = self.limiter.door(ip);
        let origin = head.single("origin").ok().flatten();
        let protocols = head
            .all("sec-websocket-protocol")
            .collect::<Vec<_>>()
            .join(",");
        // `Host` was checked against the gate's own by `route`; the gate checks it again. A right
        // credential opens whatever the door says.
        let host = Some(self.gate.host.as_str());
        let checked = self.gate.check(host, origin, Some(protocols.as_str()));
        // The session that opens the socket is tied to it: signed out or expired, it closes.
        let watch = match checked {
            Ok(Credential::Session) => self.gate.watch_session(Some(protocols.as_str())),
            _ => None,
        };
        let checked = match (checked, &watch) {
            // Signed out between the check and the watch.
            (Ok(Credential::Session), None) => Err(Refusal {
                status: 401,
                reason: "the session ended".into(),
                bad_credential: true,
                failures: 1,
                ip_only: false,
            }),
            (other, _) => other,
        };
        if let Err(refusal) = checked {
            let response = match (refusal.bad_credential, door.wait()) {
                (true, Some(wait)) => session_http::too_many(wait),
                _ => Response::text(refusal.status, "refused"),
            };
            if refusal.bad_credential {
                let what = "wrong key or session at a WebSocket handshake";
                self.bad_credentials(ip, what, refusal.failures, refusal.ip_only);
            } else {
                self.logs.log_from("refused handshake", ip, || {
                    format!(
                        "papote-server: refused a WebSocket from {ip} ({}): {}",
                        refusal.status, refusal.reason
                    )
                });
            }
            return self.answer(&mut stream, response, deadline).await;
        }
        self.limiter.success(ip);
        let replay = Replay::new(head.raw, stream);
        let callback = |_: &WsRequest, resp: WsResponse| -> Result<WsResponse, ErrorResponse> {
            Ok(accepted(resp))
        };
        let shaking = tokio_tungstenite::accept_hdr_async(replay, callback);
        if let Ok(Ok(ws)) = timeout_at(deadline, shaking).await {
            connection::serve(app, ws, conn, seat, watch).await;
        }
    }

    /// The answer to a plain HTTP request: the session endpoint, the shell's files or 404.
    async fn plain<R: AsyncRead + Unpin>(
        &self,
        head: &Head,
        reader: &mut R,
        ip: IpAddr,
        deadline: Instant,
    ) -> Response {
        let path = head.target.split('?').next().unwrap_or_default();
        let response = if path == SESSION_PATH {
            session_http::handle(self, head, reader, ip, deadline).await
        } else if path == SESSIONS_PATH {
            session_http::handle_all(self, head, ip)
        } else if let Some(shell) = &self.shell {
            serve_static(shell, head).await
        } else {
            Response::text(404, "not found")
        };
        if head.method == "HEAD" {
            response.without_body()
        } else {
            response
        }
    }

    async fn answer<W: AsyncWrite + Unpin>(&self, out: &mut W, response: Response, by: Instant) {
        // The peer may be gone already: nothing is left to tell it. One that takes nothing before
        // the connection's deadline is given up on: the seat goes back with the return.
        let left = by.saturating_duration_since(Instant::now());
        let _ = http::write_response_within(out, &response, &self.policy, left).await;
    }
}

fn is_websocket(head: &Head) -> bool {
    head.method == "GET"
        && head.has_token("connection", "upgrade")
        && head.has_token("upgrade", "websocket")
}

/// The handshake's answer once it passed: Papote's subprotocol, chosen (the token is never
/// echoed).
fn accepted(mut resp: WsResponse) -> WsResponse {
    resp.headers_mut().insert(
        header::SEC_WEBSOCKET_PROTOCOL,
        HeaderValue::from_static(PROTOCOL),
    );
    resp
}

async fn serve_static(shell: &ShellDir, head: &Head) -> Response {
    if !matches!(head.method.as_str(), "GET" | "HEAD") {
        return Response::text(405, "GET only").with("Allow", "GET, HEAD");
    }
    let path = match shell.resolve(&head.target).await {
        Lookup::File(path) => path,
        Lookup::NotFound => return Response::text(404, "not found"),
        Lookup::Bad => return Response::text(400, "bad path"),
    };
    let Some((file, len)) = static_files::open_file(&path).await else {
        return Response::text(404, "not found");
    };
    let page = path.file_name().is_some_and(|n| n == "index.html");
    let cache = if page {
        "no-cache"
    } else {
        "public, max-age=3600"
    };
    Response::file(200, static_files::content_type(&path), file, len).with("Cache-Control", cache)
}

#[cfg(test)]
#[path = "front_tests.rs"]
mod tests;
