//! The loopback listener a sign-in's browser comes back to (wiki: External MCP servers › OAuth
//! 2.1, Redirect): `http://127.0.0.1:<port>/callback`, on a port the OS picks, for one sign-in.
//! [`Loopback`] serves it to the core's [`LoopbackListener`] port.
//!
//! It answers `GET /callback` only, and only with the `Host` it was given
//! (`127.0.0.1:<port>`), so a page in the browser cannot reach it under another name; any
//! other request is answered `404` (or `400`) and the wait goes on. It takes **one** callback
//! and closes: a later connection is refused. It also closes after its time
//! ([`SIGN_IN_WAIT`]) or when cancelled. Each connection is read on its own, so a browser's
//! silent preconnection does not hold up the callback.
//!
//! The browser's tab is kept waiting until the sign-in has ended, then shown a small page
//! saying how; its words never hold the callback's code or state. HTTP/1 by hand: a request
//! line and headers, no body.

use async_trait::async_trait;
use papote_core::link::LinkError;
use papote_core::link::secrets::hide_secrets;
use papote_core::oauth::ports::{LoopbackListener, SignInCallback, SignInEnd, SignInRedirect};
use papote_core::secret_store::SecretText;
use std::net::Ipv4Addr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Notify, oneshot};
use tokio::task::JoinSet;

/// How long a sign-in waits for the browser.
pub const SIGN_IN_WAIT: Duration = Duration::from_secs(5 * 60);

/// How long one connection may take to send its request.
const REQUEST_WAIT: Duration = Duration::from_secs(5);

/// The longest request head read: an authorization code and a state fit many times over.
const MAX_HEAD: usize = 16 * 1024;

/// Connections read at once.
const MAX_READING: usize = 16;

/// Connections taken in all for one sign-in.
const MAX_ACCEPTED: usize = 256;

/// Bytes read from a connection at a time while reading its head.
const HEAD_CHUNK: usize = 2048;

/// What the browser is told when Papote stopped waiting for the sign-in's end.
const STOPPED: &str = "Papote stopped the sign-in";

/// The core's [`LoopbackListener`] port: each listener waits `wait` for the browser.
#[derive(Debug, Clone, Copy)]
pub struct Loopback {
    wait: Duration,
}

impl Loopback {
    /// Listeners that wait [`SIGN_IN_WAIT`] for the browser.
    pub fn new() -> Self {
        Self::waiting(SIGN_IN_WAIT)
    }

    /// Listeners that wait `wait` for the browser (tests shorten it).
    pub fn waiting(wait: Duration) -> Self {
        Self { wait }
    }
}

impl Default for Loopback {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl LoopbackListener for Loopback {
    async fn listen(&self) -> Result<SignInRedirect, LinkError> {
        listen(self.wait).await
    }
}

/// The `state` of the sign-in the listener waits for. A request whose `state` is another is
/// answered `400` and the wait goes on, so a page of the computer cannot end the sign-in with
/// a callback of its own. Until it is set (the address is built after the listener opens), a
/// callback must still carry a `state`.
#[derive(Debug, Clone, Default)]
pub struct ExpectedState(Arc<Mutex<Option<String>>>);

impl ExpectedState {
    /// Sets the `state` the browser must bring back.
    pub fn set(&self, state: impl Into<String>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(state.into());
    }

    /// Whether `query` carries exactly one `state`, and the expected one once it is set.
    pub(crate) fn accepts(&self, query: &str) -> bool {
        let mut states = url::form_urlencoded::parse(query.as_bytes())
            .filter(|(name, _)| name == "state")
            .map(|(_, value)| value.into_owned());
        let (Some(state), None) = (states.next(), states.next()) else {
            return false;
        };
        match &*self.0.lock().unwrap_or_else(PoisonError::into_inner) {
            Some(expected) => *expected == state,
            None => !state.is_empty(),
        }
    }
}

/// Opens a listener on `127.0.0.1` for one sign-in, closed after `wait` without a callback.
/// Must be called within a tokio runtime: the listener runs on it.
pub async fn listen(wait: Duration) -> Result<SignInRedirect, LinkError> {
    listen_expecting(wait).await.map(|(redirect, _)| redirect)
}

/// [`listen`], and the handle to give the sign-in's `state` to once it is drawn.
pub async fn listen_expecting(
    wait: Duration,
) -> Result<(SignInRedirect, ExpectedState), LinkError> {
    let unable = |e: std::io::Error| {
        LinkError::Failed(format!(
            "Papote could not listen for the browser's answer: {e}"
        ))
    };
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .map_err(unable)?;
    let port = listener.local_addr().map_err(unable)?.port();
    let host = format!("127.0.0.1:{port}");
    let (sender, receiver) = oneshot::channel();
    let cancel = Arc::new(Notify::new());
    let expected = ExpectedState::default();
    let serving = Serving {
        host: host.clone(),
        wait,
        expected: expected.clone(),
    };
    tokio::spawn(serve(listener, serving, cancel.clone(), sender));
    let given = expected.clone();
    let redirect = SignInRedirect {
        expect_state: Arc::new(move |state| given.set(state)),
        uri: format!("http://{host}/callback"),
        callback: Box::pin(async move { receiver.await.unwrap_or(Err(SignInEnd::Cancelled)) }),
        // A stored permit: a cancel before the listener waits still counts.
        cancel: Arc::new(move || cancel.notify_one()),
    };
    Ok((redirect, expected))
}

/// What a listener checks of a request, and how long it waits.
struct Serving {
    host: String,
    wait: Duration,
    expected: ExpectedState,
}

type Outcome = Result<SignInCallback, SignInEnd>;

/// Waits for the one callback, the time, a cancel, or the sign-in dropping its wait; then
/// closes the listener, hands the callback over and tells the browser how it ended.
async fn serve(
    listener: TcpListener,
    serving: Serving,
    cancel: Arc<Notify>,
    mut sender: oneshot::Sender<Outcome>,
) {
    let wait = serving.wait;
    let got = tokio::select! {
        got = first_callback(&listener, &serving) => Ok(got),
        () = cancel.notified() => Err(SignInEnd::Cancelled),
        () = tokio::time::sleep(wait) => Err(SignInEnd::TimedOut),
        () = sender.closed() => return,
    };
    drop(listener);
    let (stream, query) = match got {
        Ok(got) => got,
        Err(end) => {
            let _ = sender.send(Err(end));
            return;
        }
    };
    let (told, said) = oneshot::channel();
    let callback = SignInCallback {
        query: query.clone(),
        answer: Box::new(move |outcome| {
            let _ = told.send(outcome);
        }),
    };
    let outcome = if sender.send(Ok(callback)).is_ok() {
        tokio::time::timeout(wait, said)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_else(|| Err(STOPPED.into()))
    } else {
        Err(STOPPED.into())
    };
    answer(stream, "200 OK", &page(outcome, &query)).await;
}

/// The first connection that sends `GET /callback` with the right `Host` and the expected
/// `state`, and its query. Every other is answered and closed; each is read apart from the
/// others. At most [`MAX_READING`] are read at once and [`MAX_ACCEPTED`] in all: past those,
/// a connection is closed unread, so a flood cannot hold the listener's memory or time.
async fn first_callback(listener: &TcpListener, serving: &Serving) -> (TcpStream, String) {
    let mut reading = JoinSet::new();
    let mut accepted_count = 0usize;
    loop {
        tokio::select! {
            accepted = listener.accept() => match accepted {
                Ok((stream, _)) => {
                    if reading.len() >= MAX_READING || accepted_count >= MAX_ACCEPTED {
                        drop(stream);
                        continue;
                    }
                    accepted_count += 1;
                    reading.spawn(read_one(
                        stream,
                        serving.host.clone(),
                        serving.expected.clone(),
                    ));
                }
                // A connection that failed on the way in: wait for the next.
                Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
            },
            Some(Ok(Some(found))) = reading.join_next() => return found,
        }
    }
}

/// Reads one request: the connection and the query when it is the callback; else answers it
/// and gives `None`.
async fn read_one(
    mut stream: TcpStream,
    host: String,
    expected: ExpectedState,
) -> Option<(TcpStream, String)> {
    let head = tokio::time::timeout(REQUEST_WAIT, read_head(&mut stream)).await;
    let Ok(Some(head)) = head else {
        answer(
            stream,
            "400 Bad Request",
            "Papote did not understand this request.",
        )
        .await;
        return None;
    };
    match callback_query(&head, &host) {
        Ok(query) if expected.accepts(&query) => Some((stream, query)),
        Ok(_) => {
            answer(stream, "400 Bad Request", "This is not Papote's sign-in.").await;
            None
        }
        Err((status, text)) => {
            answer(stream, status, text).await;
            None
        }
    }
}

/// The request's head, up to its empty line; `None` when it is cut off or too long.
async fn read_head(stream: &mut TcpStream) -> Option<String> {
    let mut head = Vec::new();
    // On the heap: held across the await, an array would sit inline in every future above it,
    // which an unoptimised build copies in each poll frame up the chain.
    let mut chunk = vec![0u8; HEAD_CHUNK];
    while !head.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 || head.len() + n > MAX_HEAD {
            return None;
        }
        head.extend_from_slice(&chunk[..n]);
    }
    String::from_utf8(head).ok()
}

/// The query of a `GET /callback` sent to `host`, or the status and words to answer.
fn callback_query(head: &str, host: &str) -> Result<String, (&'static str, &'static str)> {
    let mut lines = head.split("\r\n");
    let mut request = lines.next().unwrap_or_default().split(' ');
    let (method, target) = (request.next(), request.next().unwrap_or_default());
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    if method != Some("GET") || path != "/callback" {
        return Err(("404 Not Found", "Nothing here."));
    }
    let hosts: Vec<&str> = lines
        .filter_map(|line| line.split_once(':'))
        .filter(|(name, _)| name.trim().eq_ignore_ascii_case("host"))
        .map(|(_, value)| value.trim())
        .collect();
    if hosts != [host] {
        return Err(("400 Bad Request", "This address is not Papote's."));
    }
    Ok(query.to_owned())
}

/// The page the browser shows at the end, its words cleaned of every value of `query`.
fn page(outcome: Result<(), String>, query: &str) -> String {
    let words = match outcome {
        Ok(()) => return "You are signed in to Papote. You can close this tab.".into(),
        Err(words) => words,
    };
    let values: Vec<SecretText> = url::form_urlencoded::parse(query.as_bytes())
        .map(|(_, value)| SecretText::new(value.into_owned()))
        .collect();
    let words = hide_secrets(&words, &values);
    let words = words.trim_end_matches('.');
    format!("The sign-in failed: {words}. Go back to Papote.")
}

/// Answers `status` with `text` in a small HTML page, then closes the connection.
async fn answer(mut stream: TcpStream, status: &str, text: &str) {
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Papote</title></head>\
         <body><p>{}</p></body></html>",
        escape(text)
    );
    let reply = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\n\
         Content-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\n\
         Content-Security-Policy: default-src 'none'\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    // Best effort: a browser that went away has nothing left to read.
    let _ = stream.write_all(reply.as_bytes()).await;
    let _ = stream.shutdown().await;
}

/// `text` safe inside HTML.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = "127.0.0.1:5000";

    /// A connection's future holds no read buffer: held across the await, an array sits inline
    /// in the future, which an unoptimised build copies in each poll frame.
    #[tokio::test]
    async fn a_connections_future_stays_small() {
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .await
            .expect("bound");
        let address = listener.local_addr().expect("its address");
        let stream = TcpStream::connect(address).await.expect("connected");
        let size =
            std::mem::size_of_val(&read_one(stream, HOST.to_owned(), ExpectedState::default()));
        assert!(size < HEAD_CHUNK, "a connection's future is {size} bytes");
    }

    #[test]
    fn only_a_get_of_the_callback_to_the_right_host_is_taken() {
        let ok = "GET /callback?code=c&state=s HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n\r\n";
        assert_eq!(callback_query(ok, HOST).unwrap(), "code=c&state=s");
        let bare = "GET /callback HTTP/1.1\r\nhost:127.0.0.1:5000\r\n\r\n";
        assert_eq!(callback_query(bare, HOST).unwrap(), "");
        for (head, status) in [
            (
                "GET /favicon.ico HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n\r\n",
                "404 Not Found",
            ),
            (
                "POST /callback HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n\r\n",
                "404 Not Found",
            ),
            (
                "GET /callback HTTP/1.1\r\nHost: localhost:5000\r\n\r\n",
                "400 Bad Request",
            ),
            ("GET /callback HTTP/1.1\r\n\r\n", "400 Bad Request"),
            (
                "GET /callback HTTP/1.1\r\nHost: 127.0.0.1:5000\r\nHost: evil\r\n\r\n",
                "400 Bad Request",
            ),
        ] {
            assert_eq!(callback_query(head, HOST).unwrap_err().0, status, "{head}");
        }
    }

    #[test]
    fn the_page_never_shows_the_code_or_the_state() {
        let query = "code=secret-code-1&state=secret-state-1";
        let words = "the server said secret-code-1 <b>no</b>.".to_owned();
        let page = page(Err(words), query);
        assert!(!page.contains("secret-code-1"), "{page}");
        assert!(page.starts_with("The sign-in failed: the server said ‹hidden›"));
        assert!(page.ends_with("<b>no</b>. Go back to Papote."));
        assert!(escape(&page).contains("&lt;b&gt;"));
        assert!(super::page(Ok(()), query).starts_with("You are signed in"));
    }
}
