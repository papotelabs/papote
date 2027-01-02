//! The listener: bound where `--listen` says (`127.0.0.1:<port>` by default), each connection
//! accepted handed to the front door ([`crate::front`]) in a task of its own.

use crate::accept_pause::AcceptPause;
use crate::auth::{Gate, Token};
use crate::front::{Front, Limits, content_security_policy};
use crate::http::Policy;
use crate::log_throttle::{LOG_GAP, LogThrottle};
use crate::methods::App;
use crate::network::Network;
use crate::rate_limit::RateLimiter;
use crate::seats::{Full, Seats};
use crate::sessions::{Sessions, system_now};
use crate::static_files::ShellDir;
use crate::tls;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use tokio::net::TcpListener;
use tokio::task::JoinHandle;

/// Listens on `127.0.0.1:<port>` (0: the OS picks). Never on another interface.
pub async fn bind(port: u16) -> std::io::Result<TcpListener> {
    TcpListener::bind(("127.0.0.1", port)).await
}

/// Listens on `addr`: `--listen`, already checked ([`Network`]).
pub async fn bind_addr(addr: SocketAddr) -> std::io::Result<TcpListener> {
    TcpListener::bind(addr).await
}

/// The `Host` of a loopback listen with no public origin: the address bound (`--listen
/// 127.0.0.2:7420` is reached as `127.0.0.2:7420`). An unspecified address has no name to be
/// reached by: it keeps the loopback one.
fn loopback_host(bound: IpAddr, port: u16) -> String {
    match bound {
        IpAddr::V6(v6) if !v6.is_unspecified() => format!("[{v6}]:{port}"),
        IpAddr::V6(_) => format!("[::1]:{port}"),
        IpAddr::V4(v4) if !v4.is_unspecified() => format!("{v4}:{port}"),
        IpAddr::V4(_) => format!("{}:{port}", Ipv4Addr::LOCALHOST),
    }
}

/// The front door for `network`: the gate (its `Host`: the public origin's authority, else the
/// loopback address), the limiter, the shell's files and TLS, all read now, so a missing
/// certificate or folder fails the start rather than the first request. `port` is the port
/// actually bound. The error says what to fix, never anything of a key.
pub fn build_front(
    network: &Network,
    token: Token,
    mut origins: Vec<String>,
    port: u16,
) -> Result<Front, String> {
    let host = match &network.public_origin {
        Some(public) => public.authority(),
        None => loopback_host(network.listen.ip(), port),
    };
    let connect = match &network.public_origin {
        Some(public) => public.socket_origin(),
        None => format!("ws://{host}"),
    };
    let sessions = network
        .public_origin
        .as_ref()
        .map(|_| Arc::new(Sessions::new(system_now())));
    if let Some(public) = &network.public_origin {
        origins.push(public.origin());
    }
    let shell = network
        .shell_dir
        .as_deref()
        .map(ShellDir::open)
        .transpose()
        .map_err(|e| format!("--shell-dir cannot be served ({e})"))?;
    let tls = network
        .tls
        .as_ref()
        .map(tls::TlsHandle::open)
        .transpose()?
        .map(Arc::new);
    // The local sidecar's only peer is the person's own machine; a remote backend counts the
    // connections of each client address.
    let limits = match network.public_origin {
        Some(_) => Limits::remote(),
        None => Limits::local(),
    };
    Ok(Front {
        gate: Gate {
            host,
            token,
            origins,
            sessions,
        },
        limiter: RateLimiter::new(system_now()),
        trusted: network.trusted_proxies.clone(),
        proxy_peers_only: network.proxy_peers_only(),
        public_origin: network.public_origin.clone(),
        shell,
        policy: Policy {
            csp: content_security_policy(&connect),
            hsts: network.hsts(),
        },
        tls,
        limits,
        logs: LogThrottle::stderr(system_now(), LOG_GAP),
        downloads: OnceLock::new(),
    })
}

/// What the line that says `peer` was closed for not being a trusted proxy ends with; `None`:
/// no line. A peer from beyond this machine always has its line. One of this machine's own is
/// said once only (`said` remembers): the image's health probe connects from 127.0.0.1 every
/// 30 s, and each of its connections would be a line, for as long as the server runs.
fn closed_peer_note(peer: IpAddr, said: &mut bool) -> Option<&'static str> {
    if !peer.to_canonical().is_loopback() {
        return Some("");
    }
    (!std::mem::replace(said, true)).then_some(
        " (this machine's own address, as a health probe's is: said this once only; a proxy \
         on this machine must be named by --trusted-proxy too)",
    )
}

/// Accepts connections until the task is aborted, on the local sidecar's terms: `Host`
/// `127.0.0.1:<port>`, the access key `token`, the given `origins`.
pub fn serve(
    listener: TcpListener,
    app: Arc<App>,
    token: Token,
    origins: Vec<String>,
) -> std::io::Result<JoinHandle<()>> {
    let port = listener.local_addr()?.port();
    let front =
        build_front(&Network::local(port), token, origins, port).map_err(std::io::Error::other)?;
    serve_front(listener, app, Arc::new(front))
}

/// Aborts its task when dropped.
struct AbortOnDrop(JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Accepts connections until the task is aborted. Each is checked by `front` before any
/// socket of the server's opens.
pub fn serve_front(
    listener: TcpListener,
    app: Arc<App>,
    front: Arc<Front>,
) -> std::io::Result<JoinHandle<()>> {
    // A remote backend's browsers may ask for Web Push; the local sidecar's never do.
    if let Some(public) = &front.public_origin {
        let fingerprint = front.gate.token.fingerprint(crate::push::KEY_LABEL);
        app.push
            .activate(public, fingerprint, front.gate.sessions.as_ref());
    }
    accept_loop(listener, app, front)
}

/// Like [`serve_front`] for a listener beyond the server's main one (the phone's, on the LAN):
/// same front door, seats and limits, but it never takes over Web Push, which belongs to the
/// main listener's origin and sessions.
pub fn serve_secondary(
    listener: TcpListener,
    app: Arc<App>,
    front: Arc<Front>,
) -> std::io::Result<JoinHandle<()>> {
    accept_loop(listener, app, front)
}

/// The next connection's number, one sequence for every listener of the process: the hub and the
/// streams tell connections apart by it.
static NEXT_CONN: AtomicU64 = AtomicU64::new(1);

fn accept_loop(
    listener: TcpListener,
    app: Arc<App>,
    front: Arc<Front>,
) -> std::io::Result<JoinHandle<()>> {
    let seats = Seats::new(front.limits.seats, front.limits.per_ip_seats);
    // A renewed certificate is picked up without a restart; the look ends with the accept loop.
    let reload = front
        .tls
        .clone()
        .map(|tls| AbortOnDrop(tokio::spawn(tls.watch(tls::RELOAD_EVERY))));
    Ok(tokio::spawn(async move {
        let _reload = reload;
        let mut pause = AcceptPause::default();
        // Whether a peer of this machine was already said to be closed for not being a proxy.
        let mut local_said = false;
        loop {
            match listener.accept().await {
                Ok((stream, peer)) => {
                    pause.reset();
                    // Clear text beyond this machine, a TLS proxy in front: no one else may
                    // talk to this port (a key sent to it would travel in the clear). Closed
                    // before anything is read or answered.
                    if front.proxy_peers_only && !front.is_trusted(peer.ip()) {
                        let ip = peer.ip();
                        if let Some(note) = closed_peer_note(ip, &mut local_said) {
                            front.logs.log_from("not a proxy", ip, || {
                                format!("papote-server: closed {ip}: not a trusted proxy{note}")
                            });
                        }
                        continue;
                    }
                    // Too many connections still before their handshake, in all or from this
                    // address (only the peer is known now: a trusted proxy is counted per client
                    // later). When all are taken, the oldest one without a whole request head
                    // gives its seat up; only when there is none is this one dropped (its socket
                    // closes here), rather than let idle ones use up the descriptors.
                    let trusted = front.is_trusted(peer.ip());
                    let seat = match seats.take_or_evict(peer.ip(), trusted).await {
                        Ok(seat) => seat,
                        Err(full) => {
                            let ip = peer.ip();
                            front.logs.log(
                                match full {
                                    Full::Everywhere => "seats full",
                                    Full::ThisAddress => "seats of an address",
                                },
                                || match full {
                                    Full::Everywhere => "papote-server: too many unauthenticated \
                                                         connections, one dropped"
                                        .to_owned(),
                                    Full::ThisAddress => format!(
                                        "papote-server: {ip} holds too many unauthenticated \
                                         connections, one dropped"
                                    ),
                                },
                            );
                            continue;
                        }
                    };
                    let conn = NEXT_CONN.fetch_add(1, Ordering::Relaxed);
                    let serving = front.clone().serve(app.clone(), stream, peer, conn, seat);
                    tokio::spawn(serving);
                }
                Err(e) => {
                    // A lasting error (out of file handles) fails every accept at once: wait
                    // before the next, rather than spin and flood the log.
                    let wait = pause.next();
                    eprintln!("papote-server: accept failed: {e}; retrying in {wait:?}");
                    tokio::time::sleep(wait).await;
                }
            }
        }
    }))
}

#[cfg(test)]
#[path = "listen_tests.rs"]
mod tests;
