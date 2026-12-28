//! The little HTTP/1.1 the server speaks on its port: a request head read with hard limits and
//! strict syntax, answers that always close the connection and always carry the security
//! headers, and an adapter that gives a socket back its first bytes for the WebSocket handshake.
//!
//! No keep-alive, no chunked bodies, no pipelining: one request, one answer, close.

use crate::idle_write::IdleLimit;
use std::fmt;
use std::pin::Pin;
use std::task::{Context, Poll};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, ReadBuf};

/// Most bytes of a request head (request line and headers).
pub const MAX_HEAD: usize = 16 * 1024;
/// Most header lines of a request.
pub const MAX_HEADERS: usize = 64;
/// Longest request target.
pub const MAX_TARGET: usize = 2048;

/// A request head read from a socket. Its `Debug` shows the method, the target, the names of
/// the headers with the length of each value, and the byte counts: the raw bytes hold the key,
/// a session and a sign-in body.
pub struct Head {
    /// `GET`, `POST`, ...
    pub method: String,
    /// The request target as sent (path and query).
    pub target: String,
    headers: Vec<(String, String)>,
    /// Everything read from the socket so far: the head and any bytes after it.
    pub raw: Vec<u8>,
    /// Where the head ends in `raw` (the body, if any, begins there).
    pub head_len: usize,
}

impl fmt::Debug for Head {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // The target may carry a query: it is shown, a credential is never sent in one.
        let headers: Vec<String> = self
            .headers
            .iter()
            .map(|(name, value)| format!("{name}: [{} bytes]", value.len()))
            .collect();
        f.debug_struct("Head")
            .field("method", &self.method)
            .field("target", &self.target)
            .field("headers", &headers)
            .field("raw", &format_args!("[{} bytes]", self.raw.len()))
            .field("head_len", &self.head_len)
            .finish()
    }
}

/// Why a head could not be read.
#[derive(Debug, PartialEq, Eq)]
pub enum HeadError {
    /// The peer closed or the read failed before a whole head came.
    Closed,
    /// The head is longer than [`MAX_HEAD`].
    TooLarge,
    /// The head is not valid; the text says what, for the log.
    Malformed(&'static str),
}

/// A header that must appear once appeared more than once.
#[derive(Debug, PartialEq, Eq)]
pub struct Repeated;

impl Head {
    /// The value of header `name` when it appears once; `Err` when it appears more than once
    /// (a request with two `Host` or two `Content-Length` is refused, never guessed at).
    pub fn single(&self, name: &str) -> Result<Option<&str>, Repeated> {
        let mut found = self
            .headers
            .iter()
            .filter(|(n, _)| n.eq_ignore_ascii_case(name));
        match (found.next(), found.next()) {
            (_, Some(_)) => Err(Repeated),
            (one, None) => Ok(one.map(|(_, v)| v.as_str())),
        }
    }

    /// Every value of header `name`, in order.
    pub fn all<'a>(&'a self, name: &'a str) -> impl Iterator<Item = &'a str> {
        self.headers
            .iter()
            .filter(move |(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// Whether header `name` has a comma-separated token `token` (case-insensitive).
    pub fn has_token(&self, name: &str, token: &str) -> bool {
        self.all(name)
            .flat_map(|v| v.split(','))
            .any(|t| t.trim().eq_ignore_ascii_case(token))
    }

    /// The bytes after the head already read.
    pub fn after_head(&self) -> &[u8] {
        &self.raw[self.head_len..]
    }
}

/// Reads a request head from `reader`: at most [`MAX_HEAD`] bytes, CRLF line ends only, no
/// folded lines, no control characters. The caller bounds the time with a timeout.
pub async fn read_head<R: AsyncRead + Unpin>(reader: &mut R) -> Result<Head, HeadError> {
    let mut raw = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    // Where the next search starts: only the bytes that came since the last one, and the three
    // before them that may begin the end of the head.
    let mut scanned = 0;
    let head_len = loop {
        if let Some(at) = find_end(&raw, scanned) {
            break at;
        }
        scanned = raw.len().saturating_sub(3);
        if raw.len() >= MAX_HEAD {
            return Err(HeadError::TooLarge);
        }
        let room = (MAX_HEAD - raw.len()).min(chunk.len());
        match reader.read(&mut chunk[..room]).await {
            Ok(0) | Err(_) => return Err(HeadError::Closed),
            Ok(n) => raw.extend_from_slice(&chunk[..n]),
        }
    };
    let (method, target, headers) = parse(&raw[..head_len])?;
    Ok(Head {
        method,
        target,
        headers,
        raw,
        head_len,
    })
}

/// The index just past the blank line that ends the head, looking from `from` on.
fn find_end(raw: &[u8], from: usize) -> Option<usize> {
    raw[from..]
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| from + i + 4)
}

type Parsed = (String, String, Vec<(String, String)>);

fn parse(head: &[u8]) -> Result<Parsed, HeadError> {
    let bad = HeadError::Malformed;
    let text = std::str::from_utf8(head).map_err(|_| bad("the head is not text"))?;
    let text = &text[..text.len() - 4];
    let mut lines = text.split("\r\n");
    let request_line = lines.next().ok_or(bad("no request line"))?;
    let mut parts = request_line.split(' ');
    let (Some(method), Some(target), Some(version), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(bad("the request line is not METHOD TARGET VERSION"));
    };
    if method.is_empty() || !method.bytes().all(|b| b.is_ascii_uppercase()) || method.len() > 16 {
        return Err(bad("the method is not valid"));
    }
    if target.is_empty()
        || target.len() > MAX_TARGET
        || target
            .bytes()
            .any(|b| b <= b' ' || b == 0x7f || !b.is_ascii())
    {
        return Err(bad("the request target is not valid"));
    }
    if version != "HTTP/1.1" && version != "HTTP/1.0" {
        return Err(bad("only HTTP/1.1 is served"));
    }
    let mut headers = Vec::new();
    for line in lines {
        if headers.len() >= MAX_HEADERS {
            return Err(bad("too many headers"));
        }
        if line.starts_with([' ', '\t']) {
            return Err(bad("folded header lines are refused"));
        }
        let (name, value) = line.split_once(':').ok_or(bad("a header has no colon"))?;
        let token = |b: u8| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_`|~".contains(&b);
        if name.is_empty() || !name.bytes().all(token) {
            return Err(bad("a header name is not valid"));
        }
        let value = value.trim_matches([' ', '\t']);
        if value.bytes().any(|b| (b < b' ' && b != b'\t') || b == 0x7f) {
            return Err(bad("a header value holds a control character"));
        }
        headers.push((name.to_owned(), value.to_owned()));
    }
    Ok((method.to_owned(), target.to_owned(), headers))
}

/// What an answer carries.
enum Body {
    Bytes(Vec<u8>),
    /// An open file, sent in chunks: `len` bytes, the length announced. The file is taken out
    /// when it is sent, so an answer is written once.
    File {
        file: std::sync::Mutex<Option<tokio::fs::File>>,
        len: u64,
    },
}

impl Body {
    fn len(&self) -> u64 {
        match self {
            Self::Bytes(b) => b.len() as u64,
            Self::File { len, .. } => *len,
        }
    }
}

/// An answer. Always sent with `Connection: close`, a `Content-Length` and the security headers
/// of [`Policy`]. Its `Debug` shows the status and the body's length only: a body may hold a
/// new session.
pub struct Response {
    status: u16,
    headers: Vec<(&'static str, String)>,
    body: Body,
    head_only: bool,
}

impl fmt::Debug for Response {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Response")
            .field("status", &self.status)
            .field("body_len", &self.body.len())
            .finish()
    }
}

impl Response {
    /// An answer of `status` with `body` of `content_type`.
    pub fn new(status: u16, content_type: &str, body: impl Into<Vec<u8>>) -> Self {
        Self {
            status,
            headers: vec![("Content-Type", content_type.to_owned())],
            body: Body::Bytes(body.into()),
            head_only: false,
        }
    }

    /// An answer whose body is the first `len` bytes of `file`, read as they are sent: the file
    /// is never held in memory whole.
    pub fn file(status: u16, content_type: &str, file: tokio::fs::File, len: u64) -> Self {
        Self {
            status,
            headers: vec![("Content-Type", content_type.to_owned())],
            body: Body::File {
                file: std::sync::Mutex::new(Some(file)),
                len,
            },
            head_only: false,
        }
    }

    /// The announced length of the body.
    pub fn body_len(&self) -> u64 {
        self.body.len()
    }

    /// The bytes of body the answer puts on the wire: none for a `HEAD`.
    pub fn sent_len(&self) -> u64 {
        if self.head_only { 0 } else { self.body.len() }
    }

    /// A short plain-text answer.
    pub fn text(status: u16, message: &str) -> Self {
        Self::new(status, "text/plain; charset=utf-8", message.as_bytes())
    }

    /// A JSON answer.
    pub fn json(status: u16, value: &serde_json::Value) -> Self {
        Self::new(status, "application/json", value.to_string().into_bytes())
    }

    /// Adds a header. The value must not hold a line break (the callers pass fixed text,
    /// numbers and values they built).
    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        let value = value.into();
        debug_assert!(!value.contains(['\r', '\n']));
        self.headers.push((name, value));
        self
    }

    /// For `HEAD`: the headers (and `Content-Length`) without the body.
    pub fn without_body(mut self) -> Self {
        self.head_only = true;
        self
    }

    /// The status code.
    pub fn status(&self) -> u16 {
        self.status
    }
}

/// The headers every answer carries, whatever it is.
#[derive(Debug, Clone)]
pub struct Policy {
    /// `Content-Security-Policy`.
    pub csp: String,
    /// Send `Strict-Transport-Security` (TLS here, or a TLS proxy in front).
    pub hsts: bool,
}

fn reason(status: u16) -> &'static str {
    match status {
        200 => "OK",
        204 => "No Content",
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        408 => "Request Timeout",
        411 => "Length Required",
        413 => "Content Too Large",
        415 => "Unsupported Media Type",
        429 => "Too Many Requests",
        431 => "Request Header Fields Too Large",
        500 => "Internal Server Error",
        503 => "Service Unavailable",
        _ => "Error",
    }
}

/// Writes `response` to `out` and closes the write side.
pub async fn write_response<W: AsyncWrite + Unpin>(
    out: &mut W,
    response: &Response,
    policy: &Policy,
) -> std::io::Result<()> {
    let mut head = format!(
        "HTTP/1.1 {} {}\r\nContent-Length: {}\r\nConnection: close\r\n",
        response.status,
        reason(response.status),
        response.body.len()
    );
    let mut add = |name: &str, value: &str| {
        head.push_str(name);
        head.push_str(": ");
        head.push_str(value);
        head.push_str("\r\n");
    };
    for (name, value) in &response.headers {
        add(name, value);
    }
    if !response.headers.iter().any(|(n, _)| *n == "Cache-Control") {
        add("Cache-Control", "no-store");
    }
    add("Content-Security-Policy", &policy.csp);
    add("X-Content-Type-Options", "nosniff");
    add("Referrer-Policy", "no-referrer");
    add("X-Frame-Options", "DENY");
    add("Cross-Origin-Opener-Policy", "same-origin");
    add("Cross-Origin-Resource-Policy", "same-origin");
    if policy.hsts {
        // Not `includeSubDomains`: the sites of the other names of this host are not ours.
        add("Strict-Transport-Security", "max-age=31536000");
    }
    head.push_str("\r\n");
    out.write_all(head.as_bytes()).await?;
    if !response.head_only {
        match &response.body {
            Body::Bytes(bytes) => out.write_all(bytes).await?,
            Body::File { file, len } => send_file(out, file, *len).await?,
        }
    }
    out.flush().await?;
    out.shutdown().await
}

/// Copies the first `len` bytes of the file to `out` in chunks. A file that turned out shorter
/// than announced is an error: the answer is cut and the connection closes.
async fn send_file<W: AsyncWrite + Unpin>(
    out: &mut W,
    file: &std::sync::Mutex<Option<tokio::fs::File>>,
    len: u64,
) -> std::io::Result<()> {
    let taken = file.lock().unwrap_or_else(|e| e.into_inner()).take();
    let Some(file) = taken else {
        return Err(std::io::Error::other("the file was already sent"));
    };
    let sent = tokio::io::copy(&mut file.take(len), out).await?;
    if sent == len {
        Ok(())
    } else {
        Err(std::io::ErrorKind::UnexpectedEof.into())
    }
}

/// [`write_response`] within `limit` as a whole: a peer that does not take the answer in that
/// time is given up on. Whether the answer was written to the end.
pub async fn write_response_within<W: AsyncWrite + Unpin>(
    out: &mut W,
    response: &Response,
    policy: &Policy,
    limit: std::time::Duration,
) -> bool {
    let written = tokio::time::timeout(limit, write_response(out, response, policy)).await;
    matches!(written, Ok(Ok(())))
}

/// [`write_response_within`] for a long answer: the peer is also given up on as soon as it has
/// taken no byte for `stall` ([`IdleLimit`]), long before `limit` when it takes nothing at all.
pub async fn write_response_paced<W: AsyncWrite + Unpin>(
    out: &mut W,
    response: &Response,
    policy: &Policy,
    stall: std::time::Duration,
    limit: std::time::Duration,
) -> bool {
    let mut paced = IdleLimit::new(out, stall);
    write_response_within(&mut paced, response, policy, limit).await
}

/// A socket that first gives back bytes already read from it, then reads on: the WebSocket
/// handshake reads the request the router has already taken off the wire.
pub struct Replay<S> {
    prefix: Vec<u8>,
    at: usize,
    inner: S,
}

impl<S> Replay<S> {
    /// `inner`, with `prefix` to be read before anything more.
    pub fn new(prefix: Vec<u8>, inner: S) -> Self {
        Self {
            prefix,
            at: 0,
            inner,
        }
    }
}

impl<S: AsyncRead + Unpin> AsyncRead for Replay<S> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = &mut *self;
        if this.at < this.prefix.len() {
            let n = (this.prefix.len() - this.at).min(buf.remaining());
            buf.put_slice(&this.prefix[this.at..this.at + n]);
            this.at += n;
            return Poll::Ready(Ok(()));
        }
        Pin::new(&mut this.inner).poll_read(cx, buf)
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for Replay<S> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
