//! One connection to the proxy: which protocol, the check of a target, and the tunnel.

use crate::dial::dial;
use crate::{Credentials, Grant, Report, activity};
use papote_core::plugin::activity::ActivityOutcome;
use papote_core::plugin::network::{Reach, granting};
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

/// The SOCKS version byte that opens a SOCKS5 greeting; anything else is taken as HTTP.
const SOCKS5: u8 = 0x05;

/// How long a new connection may stay silent before its first byte. Without it a local
/// process could hold the listener's file descriptors with idle connections.
pub(crate) const FIRST_BYTE_TIMEOUT: Duration = Duration::from_secs(10);

/// How many connections may be between accept and a checked credential at once. A connection
/// arriving over the cap is dropped, so idle sockets cannot exhaust file descriptors.
pub(crate) const MAX_UNAUTHENTICATED: usize = 64;

/// The seats of the connections that have not shown a credential yet. A seat is taken at
/// accept and given back, by dropping its [`Seat`], once the credential was checked (or the
/// connection ended), so an open tunnel does not count.
#[derive(Debug, Clone)]
pub(crate) struct Preauth(Arc<Semaphore>);

/// One seat of [`Preauth`]; dropping it frees the seat.
pub(crate) type Seat = OwnedSemaphorePermit;

impl Preauth {
    pub(crate) fn new(limit: usize) -> Self {
        Self(Arc::new(Semaphore::new(limit)))
    }

    /// A seat, or `None` when all are taken.
    pub(crate) fn enter(&self) -> Option<Seat> {
        self.0.clone().try_acquire_owned().ok()
    }
}

/// Serves one accepted connection to its end. `seat` is released once the client's credential
/// has been checked.
pub(crate) async fn serve(
    stream: TcpStream,
    credentials: &Credentials,
    report: &Report,
    seat: Seat,
) -> std::io::Result<()> {
    match first_byte(&stream, FIRST_BYTE_TIMEOUT).await? {
        None => Ok(()),
        Some(SOCKS5) => crate::socks::serve(stream, credentials, report, seat).await,
        Some(_) => crate::http::serve(stream, credentials, report, seat).await,
    }
}

/// The first byte the client sends, without consuming it; `None` when it closes first or
/// stays silent for `wait`.
async fn first_byte(stream: &TcpStream, wait: Duration) -> std::io::Result<Option<u8>> {
    let mut first = [0u8; 1];
    match tokio::time::timeout(wait, stream.peek(&mut first)).await {
        Err(_) => Ok(None),
        Ok(Ok(0)) => Ok(None),
        Ok(Ok(_)) => Ok(Some(first[0])),
        Ok(Err(e)) => Err(e),
    }
}

/// What came of asking for `host:port`.
pub(crate) enum Opened {
    /// Granted and connected.
    Stream(TcpStream),
    /// Not granted, or an internal address the grant does not name: reported already.
    Refused(String),
    /// Granted but unreachable: reported already.
    Failed(String),
}

/// The host a connection to `host:port` reached by `reach` may go to under `grant`, as the
/// grant names it (what [`dial`] checks a resolved address against): an entry of its network
/// list, or for a run judged by a level ([`crate::HostJudge`]), the host itself when the judge
/// lets its entry through. A name the judge allows is still refused an internal address it
/// resolves to, unless the name is that address or `localhost`, as for a granted entry.
fn granted_host(grant: &Grant, reach: Reach, plain: bool, host: &str, port: u16) -> Option<String> {
    if let Some(entry) = granting(&grant.network, reach, host, port) {
        return Some(entry.host.clone());
    }
    let judge = grant.judge.as_ref()?;
    judge
        .allows(&entry_for(reach, plain, host, port))
        .then(|| host.trim_end_matches('.').to_ascii_lowercase())
}

/// Checks `host:port` reached by `reach` against `grant`, then connects to the address
/// checked. A refusal and a failure are reported here; a connection is reported by
/// [`finish`] when it ends, with its bytes. `plain` is a plain HTTP request (not a `CONNECT`
/// nor SOCKS5), whose refused entry is written `http://` ([`entry_for`]).
pub(crate) async fn open(
    grant: &Grant,
    reach: Reach,
    plain: bool,
    host: &str,
    port: u16,
    report: &Report,
) -> Opened {
    let target = format!("{host}:{port}");
    let Some(granted) = granted_host(grant, reach, plain, host, port) else {
        let why = if grant.judge.is_some() {
            format!(
                "{target} is not allowed for {} by the conversation's approval level",
                grant.plugin
            )
        } else {
            format!("{target} is not in the network grant of {}", grant.plugin)
        };
        if let Some(watch) = &grant.watch {
            watch.add(entry_for(reach, plain, host, port));
        }
        report(activity(
            grant,
            target,
            ActivityOutcome::Refused,
            0,
            Some(why.clone()),
        ));
        return Opened::Refused(why);
    };
    match dial(&granted, host, port).await {
        Ok((stream, _)) => Opened::Stream(stream),
        Err(e) => {
            let (outcome, why) = (
                if e.is_refusal() {
                    ActivityOutcome::Refused
                } else {
                    ActivityOutcome::Failed
                },
                e.to_string(),
            );
            report(activity(grant, target, outcome, 0, Some(why.clone())));
            if e.is_refusal() {
                Opened::Refused(why)
            } else {
                Opened::Failed(why)
            }
        }
    }
}

/// The grant entry that would allow `host:port` reached by `reach`: `tcp://host:port` over
/// SOCKS5. Over HTTP, a `plain` request (`GET http://host:port/`, whose scheme the proxy sees)
/// is `http://host[:port]`, the port written unless it is 80. A `CONNECT` tunnel (not `plain`)
/// is `http://host` for port 80 and `https://host[:port]` otherwise: the proxy cannot see its
/// content, so it cannot tell a tunnel to a plain-HTTP port apart; HTTPS is by far the common
/// case.
pub(crate) fn entry_for(reach: Reach, plain: bool, host: &str, port: u16) -> String {
    let host = host.trim_end_matches('.').to_ascii_lowercase();
    let host = if host.contains(':') && !host.starts_with('[') {
        format!("[{host}]")
    } else {
        host
    };
    match (reach, plain, port) {
        (Reach::Socket, _, _) => format!("tcp://{host}:{port}"),
        (_, _, 80) => format!("http://{host}"),
        (_, true, _) => format!("http://{host}:{port}"),
        (_, false, 443) => format!("https://{host}"),
        (_, false, _) => format!("https://{host}:{port}"),
    }
}

/// Where one connection goes, as [`open`] checked it: what [`revoked`] checks again.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Target<'a> {
    pub(crate) reach: Reach,
    /// A plain HTTP request, not a `CONNECT` nor SOCKS5 ([`entry_for`]).
    pub(crate) plain: bool,
    pub(crate) host: &'a str,
    pub(crate) port: u16,
}

/// Resolves once `target` is no longer granted under `grant`'s credential: its hosts changed
/// ([`Credentials::set_network`]) to a list that no longer names it, or the credential was
/// withdrawn, revoked or replaced by a new start's. Never resolves while it stays granted, so
/// a connection racing it ends with the revoke, not with the next one.
pub(crate) async fn revoked(grant: &Grant, target: Target<'_>) -> String {
    let mut hosts = grant.hosts.clone();
    loop {
        if hosts.changed().await.is_err() {
            return format!("ended: the credential of {} was withdrawn", grant.plugin);
        }
        let now = Grant {
            network: hosts.borrow_and_update().clone(),
            ..grant.clone()
        };
        let Target {
            reach,
            plain,
            host,
            port,
        } = target;
        if granted_host(&now, reach, plain, host, port).is_none() {
            return format!(
                "ended: {host}:{port} is no longer in the network grant of {}",
                grant.plugin
            );
        }
    }
}

/// Copies both ways until both sides close, one fails, nothing moves for
/// [`IDLE`](crate::tunnel::IDLE) or the target is no longer granted ([`revoked`]), then
/// reports the connection with the bytes moved (those of a connection that failed too).
pub(crate) async fn tunnel<A, B>(
    a: &mut A,
    b: &mut B,
    grant: &Grant,
    target: Target<'_>,
    report: &Report,
) where
    A: AsyncRead + AsyncWrite + Unpin,
    B: AsyncRead + AsyncWrite + Unpin,
{
    let ended = revoked(grant, target);
    let (bytes, reason) = crate::tunnel::copy_both(a, b, crate::tunnel::IDLE, ended).await;
    let named = format!("{}:{}", target.host, target.port);
    finish(grant, named, bytes, reason, report);
}

/// Reports a connection that went through.
pub(crate) fn finish(
    grant: &Grant,
    target: String,
    bytes: u64,
    reason: Option<String>,
    report: &Report,
) {
    report(activity(
        grant,
        target,
        ActivityOutcome::Allowed,
        bytes,
        reason,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;
    use tokio::net::TcpListener;

    async fn pair() -> (TcpStream, TcpStream) {
        let listener = TcpListener::bind(("127.0.0.1", 0)).await.unwrap();
        let client = TcpStream::connect(listener.local_addr().unwrap());
        let (client, served) = tokio::join!(client, listener.accept());
        (client.unwrap(), served.unwrap().0)
    }

    #[tokio::test]
    async fn a_silent_connection_gives_up_after_the_wait_and_a_byte_is_only_peeked() {
        let (mut client, served) = pair().await;
        assert_eq!(
            first_byte(&served, Duration::from_millis(50))
                .await
                .unwrap(),
            None
        );
        client.write_all(&[SOCKS5]).await.unwrap();
        for _ in 0..2 {
            // Peeked, not consumed: the protocol side still reads it.
            let seen = first_byte(&served, Duration::from_secs(5)).await.unwrap();
            assert_eq!(seen, Some(SOCKS5));
        }
        drop(client);
    }

    #[tokio::test]
    async fn a_closed_connection_has_no_first_byte() {
        let (client, served) = pair().await;
        drop(client);
        let seen = first_byte(&served, Duration::from_secs(5)).await.unwrap();
        assert_eq!(seen, None);
    }

    #[test]
    fn connections_over_the_cap_get_no_seat_until_one_is_freed() {
        let preauth = Preauth::new(2);
        let (a, _b) = (preauth.enter().unwrap(), preauth.enter().unwrap());
        assert!(preauth.enter().is_none());
        drop(a);
        assert!(preauth.enter().is_some());
    }

    #[test]
    fn a_refused_target_is_written_as_the_entry_that_allows_it() {
        let tunnel = |host, port| entry_for(Reach::HttpProxy, false, host, port);
        assert_eq!(tunnel("Crates.IO.", 443), "https://crates.io");
        assert_eq!(tunnel("x.org", 80), "http://x.org");
        assert_eq!(tunnel("x.org", 8443), "https://x.org:8443");
        assert_eq!(entry_for(Reach::Socket, false, "db", 5432), "tcp://db:5432");
        assert_eq!(entry_for(Reach::Socket, false, "::1", 22), "tcp://[::1]:22");
    }

    #[test]
    fn a_plain_request_is_written_with_the_http_scheme_and_a_tunnel_with_https() {
        let plain = |host, port| entry_for(Reach::HttpProxy, true, host, port);
        let tunnel = |host, port| entry_for(Reach::HttpProxy, false, host, port);
        assert_eq!(plain("127.0.0.1", 5123), "http://127.0.0.1:5123");
        assert_eq!(plain("::1", 5123), "http://[::1]:5123");
        assert_eq!(plain("Localhost.", 8080), "http://localhost:8080");
        assert_eq!(plain("x.org", 80), "http://x.org");
        assert_eq!(plain("x.org", 443), "http://x.org:443");
        assert_eq!(tunnel("127.0.0.1", 5123), "https://127.0.0.1:5123");
        assert_eq!(tunnel("x.org", 443), "https://x.org");
        assert_eq!(tunnel("x.org", 80), "http://x.org");
    }
}
