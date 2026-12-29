//! The proxy's HTTP side: `CONNECT host:port` (HTTPS and anything tunnelled), and a plain
//! request in absolute form (`GET http://host/path`), one per connection.
//!
//! The credential is the password of `Proxy-Authorization: Basic`, as clients send it from
//! the userinfo of `HTTPS_PROXY`. A plain request is forwarded with `Connection: close` and
//! nothing more is read from the client after its body, so a second request on the same
//! connection cannot reach another host unchecked. A plain request whose URL is `https://` is
//! refused (the proxy does not originate TLS; clients use `CONNECT`), and so is a request body
//! sent chunked, whose end the proxy would have to parse.

use crate::io::{Opened, Seat, Target, finish, open, revoked, tunnel};
use crate::tunnel::{IDLE, Meter, Metered};
use crate::{Credentials, Grant, Report};
use base64::Engine as _;
use papote_core::plugin::network::Reach;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Largest request head read.
const MAX_HEAD: usize = 64 * 1024;

/// Bytes read from the client at a time while reading the head.
const HEAD_CHUNK: usize = 4096;

/// How long a client may take to send its request head.
const HEAD_TIMEOUT: Duration = Duration::from_secs(30);

/// One request head: its line, its headers, and the bytes read after it.
struct Head {
    method: String,
    target: String,
    version: String,
    headers: Vec<(String, String)>,
    rest: Vec<u8>,
}

impl Head {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

pub(crate) async fn serve(
    mut client: TcpStream,
    credentials: &Credentials,
    report: &Report,
    seat: Seat,
) -> std::io::Result<()> {
    let head = match tokio::time::timeout(HEAD_TIMEOUT, read_head(&mut client)).await {
        Ok(Ok(Some(head))) => head,
        Ok(Ok(None)) | Err(_) => return reply(&mut client, 400, "a request head").await,
        Ok(Err(e)) => return Err(e),
    };
    let Some(grant) = authorization(&head).and_then(|c| credentials.grant(&c)) else {
        crate::refusals::refused("refused a request without a valid credential");
        let text = "HTTP/1.1 407 Proxy Authentication Required\r\n\
                    Proxy-Authenticate: Basic realm=\"papote\"\r\n\
                    Content-Length: 0\r\nConnection: close\r\n\r\n";
        client.write_all(text.as_bytes()).await?;
        return client.shutdown().await;
    };
    // The credential holds: this connection no longer counts as unauthenticated.
    drop(seat);
    if head.method.eq_ignore_ascii_case("CONNECT") {
        connect(client, &head, &grant, report).await
    } else {
        plain(client, head, &grant, report).await
    }
}

async fn connect(
    mut client: TcpStream,
    head: &Head,
    grant: &Grant,
    report: &Report,
) -> std::io::Result<()> {
    let Some((host, port)) = split_authority(&head.target, None) else {
        return reply(&mut client, 400, "CONNECT host:port").await;
    };
    let opened = open(grant, Reach::HttpProxy, false, &host, port, report).await;
    let mut upstream = match opened {
        Opened::Stream(s) => s,
        Opened::Refused(why) => return reply(&mut client, 403, &why).await,
        Opened::Failed(why) => return reply(&mut client, 502, &why).await,
    };
    client
        .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
        .await?;
    if !head.rest.is_empty() {
        upstream.write_all(&head.rest).await?;
    }
    let target = Target {
        reach: Reach::HttpProxy,
        plain: false,
        host: &host,
        port,
    };
    tunnel(&mut client, &mut upstream, grant, target, report).await;
    Ok(())
}

async fn plain(
    mut client: TcpStream,
    head: Head,
    grant: &Grant,
    report: &Report,
) -> std::io::Result<()> {
    let Some(rest) = head.target.strip_prefix("http://") else {
        return reply(
            &mut client,
            400,
            "a plain request names an http:// URL; use CONNECT for https",
        )
        .await;
    };
    let (authority, path) = match rest.find('/') {
        Some(at) => (&rest[..at], &rest[at..]),
        None => (rest, "/"),
    };
    let Some((host, port)) = split_authority(authority, Some(80)) else {
        return reply(&mut client, 400, "a URL with a host").await;
    };
    if head.header("Transfer-Encoding").is_some() {
        return reply(&mut client, 411, "a request body with a Content-Length").await;
    }
    let Some(length) = content_length(&head.headers) else {
        return reply(&mut client, 400, "one valid Content-Length").await;
    };
    let opened = open(grant, Reach::HttpProxy, true, &host, port, report).await;
    let mut upstream = match opened {
        Opened::Stream(s) => s,
        Opened::Refused(why) => return reply(&mut client, 403, &why).await,
        Opened::Failed(why) => return reply(&mut client, 502, &why).await,
    };
    // `Host` names the target the request was granted for, never what the client wrote: a
    // different one would reach another virtual host of the allowed server.
    let mut out = format!(
        "{} {path} {}\r\nHost: {}\r\n",
        head.method,
        head.version,
        host_header(&host, port)
    );
    for (name, value) in forwarded(&head.headers) {
        out.push_str(&format!("{name}: {value}\r\n"));
    }
    out.push_str("Connection: close\r\n\r\n");
    let meter = Meter::new();
    let transfer = async {
        let mut upstream = Metered::new(&mut upstream, &meter);
        upstream.write_all(out.as_bytes()).await?;
        // The body: what was read with the head, then the rest, exactly `length` bytes.
        let already = head
            .rest
            .len()
            .min(usize::try_from(length).unwrap_or(usize::MAX));
        upstream.write_all(&head.rest[..already]).await?;
        let remaining = length - already as u64;
        tokio::io::copy(&mut (&mut client).take(remaining), &mut upstream).await?;
        let mut client = Metered::new(&mut client, &meter);
        tokio::io::copy(&mut upstream, &mut client).await?;
        client.shutdown().await
    };
    let target = Target {
        reach: Reach::HttpProxy,
        plain: true,
        host: &host,
        port,
    };
    let ended = tokio::select! {
        done = transfer => done.err().map(|e| format!("ended: {e}")),
        () = meter.idle_for(IDLE) => Some(Meter::idle_reason(IDLE)),
        why = revoked(grant, target) => Some(why),
    };
    // Scheme, host and port only: a path names what the person read, not where it went.
    finish(
        grant,
        format!("http://{host}:{port}"),
        meter.bytes(),
        ended,
        report,
    );
    Ok(())
}

/// The `Host` value for `host` and `port`: a v6 address in brackets, the port left out for 80.
fn host_header(host: &str, port: u16) -> String {
    let host = if host.contains(':') {
        format!("[{host}]")
    } else {
        host.to_owned()
    };
    if port == 80 {
        host
    } else {
        format!("{host}:{port}")
    }
}

/// The request body's length: 0 without a `Content-Length`. `None` when there are two or
/// more (even equal: a server and the proxy might pick different ones), or one that is not
/// only digits.
fn content_length(headers: &[(String, String)]) -> Option<u64> {
    let mut all = headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("content-length"));
    let Some((_, value)) = all.next() else {
        return Some(0);
    };
    if all.next().is_some() || value.is_empty() || !value.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

/// Whether `bytes` has a line feed with no carriage return before it, or a carriage return not
/// followed by a line feed (when `complete`; a trailing one may be about to be completed).
fn has_bare_line_ending(bytes: &[u8], complete: bool) -> bool {
    bytes.iter().enumerate().any(|(i, &b)| match b {
        b'\n' => i == 0 || bytes[i - 1] != b'\r',
        b'\r' => match bytes.get(i + 1) {
            Some(&next) => next != b'\n',
            None => complete,
        },
        _ => false,
    })
}

/// Headers that concern one connection, never forwarded (RFC 9110 § 7.6.1): `Connection` is
/// set again by the proxy, `Transfer-Encoding` is refused before this, and the proxy's own
/// credential never leaves it.
const HOP_BY_HOP: [&str; 9] = [
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "transfer-encoding",
    "upgrade",
];

/// The request's headers a plain request forwards: all but `Host` (written by the proxy), the
/// hop-by-hop ones and those the client's `Connection` header names.
fn forwarded(headers: &[(String, String)]) -> impl Iterator<Item = &(String, String)> {
    let named: Vec<String> = headers
        .iter()
        .filter(|(n, _)| n.eq_ignore_ascii_case("connection"))
        .flat_map(|(_, v)| v.split(','))
        .map(|token| token.trim().to_ascii_lowercase())
        .filter(|token| !token.is_empty())
        .collect();
    headers.iter().filter(move |(name, _)| {
        let name = name.to_ascii_lowercase();
        name != "host" && !HOP_BY_HOP.contains(&name.as_str()) && !named.contains(&name)
    })
}

/// Reads up to the blank line ending the head. `None`: the client closed first, or the head
/// is too large or not HTTP.
async fn read_head(client: &mut TcpStream) -> std::io::Result<Option<Head>> {
    let mut buf = Vec::new();
    // On the heap: held across the await, an array would sit inline in every future above it,
    // which an unoptimised build copies in each poll frame up the chain.
    let mut chunk = vec![0u8; HEAD_CHUNK];
    let end = loop {
        if let Some(at) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break at;
        }
        if buf.len() > MAX_HEAD || has_bare_line_ending(&buf, false) {
            return Ok(None);
        }
        let n = client.read(&mut chunk).await?;
        if n == 0 {
            return Ok(None);
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let Ok(text) = std::str::from_utf8(&buf[..end]) else {
        return Ok(None);
    };
    // A lone LF (or CR) ends a line for some servers and not for the proxy: a header it did
    // not see could be smuggled past it.
    if has_bare_line_ending(&buf[..end], true) {
        return Ok(None);
    }
    let mut lines = text.split("\r\n");
    let mut first = lines.next().unwrap_or_default().split(' ');
    let (Some(method), Some(target), Some(version)) = (first.next(), first.next(), first.next())
    else {
        return Ok(None);
    };
    let headers = lines
        .filter_map(|l| l.split_once(':'))
        .map(|(n, v)| (n.trim().to_owned(), v.trim().to_owned()))
        .collect();
    Ok(Some(Head {
        method: method.to_owned(),
        target: target.to_owned(),
        version: version.to_owned(),
        headers,
        rest: buf[end + 4..].to_vec(),
    }))
}

/// The password of `Proxy-Authorization: Basic <user:password>`: the credential.
fn authorization(head: &Head) -> Option<String> {
    let value = head.header("Proxy-Authorization")?;
    let (scheme, encoded) = value.split_once(' ')?;
    if !scheme.eq_ignore_ascii_case("basic") {
        return None;
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(encoded.trim())
        .ok()?;
    let text = String::from_utf8(decoded).ok()?;
    Some(text.split_once(':')?.1.to_owned())
}

/// `host:port` (`[v6]:port`), the port defaulting to `default` when absent.
pub(crate) fn split_authority(text: &str, default: Option<u16>) -> Option<(String, u16)> {
    let (host, port) = if let Some(rest) = text.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(p) => p.parse().ok()?,
            None if after.is_empty() => default?,
            None => return None,
        };
        (host.to_owned(), port)
    } else {
        match text.rsplit_once(':') {
            Some((host, port)) => (host.to_owned(), port.parse().ok()?),
            None => (text.to_owned(), default?),
        }
    };
    (!host.is_empty()).then_some((host, port))
}

/// A short answer that ends the connection.
async fn reply(client: &mut TcpStream, status: u16, text: &str) -> std::io::Result<()> {
    let reason = match status {
        400 => "Bad Request",
        403 => "Forbidden",
        411 => "Length Required",
        _ => "Bad Gateway",
    };
    let body = match status {
        400 | 411 => format!("papote proxy: expected {text}\n"),
        _ => format!("papote proxy: {text}\n"),
    };
    let message = format!(
        "HTTP/1.1 {status} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\n\
         Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    client.write_all(message.as_bytes()).await?;
    client.shutdown().await
}

#[cfg(test)]
mod tests {
    use super::{
        HEAD_CHUNK, content_length, forwarded, has_bare_line_ending, host_header, split_authority,
    };
    use crate::io::{Preauth, serve};
    use crate::{Credentials, Report};
    use std::sync::Arc;

    /// A connection's future holds no read buffer: held across the await, an array sits inline
    /// in every future above it, which an unoptimised build copies in each poll frame.
    #[tokio::test]
    async fn a_connections_future_stays_small() {
        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bound");
        let address = listener.local_addr().expect("its address");
        let client = tokio::net::TcpStream::connect(address)
            .await
            .expect("connected");
        let credentials = Credentials::default();
        let report: Report = Arc::new(|_| {});
        let seat = Preauth::new(1).enter().expect("a seat");
        let size = std::mem::size_of_val(&serve(client, &credentials, &report, seat));
        assert!(size < HEAD_CHUNK, "a connection's future is {size} bytes");
    }

    #[test]
    fn hop_by_hop_headers_and_those_connection_names_are_not_forwarded() {
        let headers: Vec<(String, String)> = [
            ("Host", "x.org"),
            ("Connection", "keep-alive, X-Secret-Hop"),
            ("X-Secret-Hop", "1"),
            ("Upgrade", "websocket"),
            ("TE", "trailers"),
            ("Trailer", "Expires"),
            ("Proxy-Authorization", "Basic abc"),
            ("Accept", "*/*"),
        ]
        .into_iter()
        .map(|(n, v)| (n.to_owned(), v.to_owned()))
        .collect();
        let names: Vec<&str> = forwarded(&headers).map(|(n, _)| n.as_str()).collect();
        assert_eq!(names, ["Accept"], "Host is the proxy's to write");
    }

    #[test]
    fn host_is_the_granted_target() {
        assert_eq!(host_header("example.org", 80), "example.org");
        assert_eq!(host_header("example.org", 8080), "example.org:8080");
        assert_eq!(host_header("::1", 80), "[::1]");
        assert_eq!(host_header("::1", 9), "[::1]:9");
    }

    #[test]
    fn only_one_all_digits_content_length_is_accepted() {
        let headers = |pairs: &[(&str, &str)]| -> Vec<(String, String)> {
            pairs
                .iter()
                .map(|(n, v)| ((*n).to_owned(), (*v).to_owned()))
                .collect()
        };
        assert_eq!(content_length(&headers(&[("Host", "x")])), Some(0));
        assert_eq!(
            content_length(&headers(&[("content-length", "12")])),
            Some(12)
        );
        for bad in [
            headers(&[("Content-Length", "1"), ("content-length", "1")]),
            headers(&[("Content-Length", "1"), ("Content-Length", "2")]),
            headers(&[("Content-Length", "+1")]),
            headers(&[("Content-Length", "1, 1")]),
            headers(&[("Content-Length", "")]),
            headers(&[("Content-Length", "99999999999999999999999")]),
        ] {
            assert_eq!(content_length(&bad), None, "{bad:?}");
        }
    }

    #[test]
    fn a_lone_lf_or_cr_is_a_bare_line_ending() {
        assert!(!has_bare_line_ending(b"GET / HTTP/1.1\r\nA: b\r\n", true));
        assert!(has_bare_line_ending(b"GET / HTTP/1.1\nA: b\r\n", true));
        assert!(has_bare_line_ending(b"\nA: b", false));
        assert!(has_bare_line_ending(b"A: b\rC: d", true));
        assert!(!has_bare_line_ending(b"A: b\r", false), "may be completed");
        assert!(has_bare_line_ending(b"A: b\r", true));
    }

    #[test]
    fn authorities_are_split() {
        assert_eq!(
            split_authority("example.org:443", None),
            Some(("example.org".into(), 443))
        );
        assert_eq!(
            split_authority("example.org", Some(80)),
            Some(("example.org".into(), 80))
        );
        assert_eq!(split_authority("example.org", None), None);
        assert_eq!(
            split_authority("[::1]:8080", None),
            Some(("::1".into(), 8080))
        );
        assert_eq!(split_authority(":443", None), None);
        assert_eq!(split_authority("x:99999", None), None);
    }
}
