//! What the real-engine tests share: a local site served on 127.0.0.1 and the browser on a
//! fresh profile.

// Each test binary uses its own part of this module.
#![allow(dead_code)]

use papote_browser::{Browser, BrowserError, BrowserService, EngineConfig};
use papote_core::plugin::browser::{
    BrowserAnswer, BrowserRequest, BrowserSource, OriginRules, PageAccess, PageOwner, TabList,
};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::ops::Deref;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpSocket};
use tokio::sync::{Semaphore, SemaphorePermit};

/// One answer of the site: the status line's end (`200 OK`), extra header lines (each ended by
/// `\r\n`) and the body.
pub struct Route {
    pub status: &'static str,
    pub headers: String,
    pub body: String,
}

impl Route {
    /// An HTML page.
    pub fn html(body: impl Into<String>) -> Self {
        Self {
            status: "200 OK",
            headers: "Content-Type: text/html\r\n".into(),
            body: body.into(),
        }
    }

    /// A redirect to `to`.
    pub fn redirect(to: &str) -> Self {
        Self {
            status: "302 Found",
            headers: format!("Location: {to}\r\n"),
            body: String::new(),
        }
    }
}

/// What `owner`'s page may reach when the workspace allows no other host: local hosts for an
/// agent, everything for the person.
pub fn access_of(owner: &PageOwner) -> PageAccess {
    match owner {
        PageOwner::Person | PageOwner::Tab(_) => PageAccess::Unrestricted,
        PageOwner::Conversation(_) => PageAccess::Limited(OriginRules::default()),
    }
}

/// The sockets that hold the ports of [`dead_address`], kept until the test binary ends.
static DEAD_PORTS: Mutex<Vec<TcpSocket>> = Mutex::new(Vec::new());

/// An address on 127.0.0.1 where nothing listens: a port bound, never listened on, and held
/// until the test binary ends, so a connection to it is refused. A port let go can be handed
/// out again (Linux picks ports at random) to a test's site or a browser: the request meant to
/// be refused was then answered, a 404 logged with no error.
pub async fn dead_address() -> String {
    let socket = TcpSocket::new_v4().expect("a socket");
    socket
        .bind(SocketAddr::from(([127, 0, 0, 1], 0)))
        .expect("a port");
    let address = socket.local_addr().expect("an address");
    DEAD_PORTS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(socket);
    format!("http://{address}")
}

/// An address on 127.0.0.1 that takes every connection and never answers on it: a page sent
/// there goes on loading until its caller gives up.
pub async fn stalled_address() -> String {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await.expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    tokio::spawn(async move {
        let mut held = Vec::new();
        while let Ok((socket, _)) = listener.accept().await {
            held.push(socket);
        }
    });
    address
}

/// Serves `routes` by path, anything else as a 404, one request a connection. Answers the
/// site's address.
pub async fn serve(routes: HashMap<&'static str, Route>) -> String {
    serve_on("127.0.0.1", routes).await
}

/// Answers each connection of `listener` from `routes`.
fn serve_from(listener: TcpListener, routes: HashMap<&'static str, Route>) {
    let routes = Arc::new(routes);
    tokio::spawn(async move {
        loop {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let routes = routes.clone();
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut buffer = [0u8; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    match socket.read(&mut buffer).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => request.extend_from_slice(&buffer[..n]),
                    }
                }
                let line = String::from_utf8_lossy(&request);
                let path = line.split_whitespace().nth(1).unwrap_or("/").to_owned();
                let (status, headers, body) = match routes.get(path.as_str()) {
                    Some(route) => (route.status, route.headers.as_str(), route.body.as_str()),
                    None => ("404 Not Found", "Content-Type: text/plain\r\n", "missing"),
                };
                let answer = format!(
                    "HTTP/1.1 {status}\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = socket.write_all(answer.as_bytes()).await;
                let _ = socket.shutdown().await;
            });
        }
    });
}

/// How long a test lets the browser take to answer on its debugging channel, the same for
/// every test. A start ends on that answer, the readiness signal, so this only bounds a start
/// that never answers: the first start of Edge or Chrome on a fresh CI runner (first-run setup
/// of a new profile, a cold disk) can take longer than the product's 30 s.
pub const START_BUDGET: Duration = Duration::from_secs(120);

/// One browser at a time in a test binary. The tests of a binary run in parallel and each
/// starts its own browser, a tree of processes: on a small runner several starting and
/// loading at once starve each other until a start, an open or a call runs past its bound,
/// failing tests at random. Each test that runs a browser holds this from before its start
/// until it is done with it.
static TURN: Semaphore = Semaphore::const_new(1);

/// Waits for this test's turn to run a browser; it ends when the answer is dropped.
pub async fn turn() -> SemaphorePermit<'static> {
    TURN.acquire().await.expect("the gate is never closed")
}

/// A started browser with its test's turn ([`turn`]): the browser is let go before the turn.
pub struct Held {
    browser: Browser,
    _turn: SemaphorePermit<'static>,
}

impl Held {
    /// The same browser through `change` (`with_lookup`…), the turn kept.
    pub fn map(self, change: impl FnOnce(Browser) -> Browser) -> Self {
        Self {
            browser: change(self.browser),
            _turn: self._turn,
        }
    }
}

impl Deref for Held {
    type Target = Browser;

    fn deref(&self) -> &Browser {
        &self.browser
    }
}

/// The browser on a fresh profile in `data`, or `None` when this machine has no browser and is
/// not Windows.
pub async fn browser(data: &tempfile::TempDir) -> Option<Held> {
    browser_of(EngineConfig::new(data.path())).await
}

/// The browser on `config`, as [`browser`], once it is this test's [`turn`].
pub async fn browser_of(mut config: EngineConfig) -> Option<Held> {
    let turn = turn().await;
    config.start_timeout = START_BUDGET;
    let service = BrowserService::new(config);
    match service.start().await {
        Ok(info) => println!("engine: {} ({})", info.browser, info.product),
        Err(e @ BrowserError::NotFound { .. }) if !cfg!(windows) => {
            println!("skipped: {e}");
            return None;
        }
        Err(e) => panic!("the engine did not start: {e}"),
    }
    Some(Held {
        browser: Browser::new(service),
        _turn: turn,
    })
}

/// The page's own text of a `read` from an agent's page: the untrusted markers taken off.
pub fn unmarked(text: &str) -> &str {
    use papote_core::plugin::browser::{UNTRUSTED_CLOSE, UNTRUSTED_OPEN};
    text.strip_prefix(UNTRUSTED_OPEN)
        .and_then(|t| t.strip_prefix('\n'))
        .and_then(|t| t.strip_suffix(UNTRUSTED_CLOSE))
        .and_then(|t| t.strip_suffix('\n'))
        .unwrap_or_else(|| panic!("not marked untrusted: {text:?}"))
}

/// Serves `routes` as [`serve`] does, on the loopback address `ip` (`127.0.0.2`: a host an
/// agent's page reaches only when `allowedHosts` lists it, and which is not one of the
/// machine's own names).
pub async fn serve_on(ip: &str, routes: HashMap<&'static str, Route>) -> String {
    let listener = TcpListener::bind((ip, 0)).await.expect("a port");
    let address = format!("http://{}", listener.local_addr().expect("an address"));
    serve_from(listener, routes);
    address
}

/// How long [`wait_for_tabs`] looks for its condition: a cold engine on a slow runner takes
/// several seconds to load a page.
const TABS_DEADLINE: Duration = Duration::from_secs(30);

/// Polls the person's tab list until `ready` holds for it, and answers that list. The person's
/// `open` answers after a second at most while the page goes on loading, so what the tab shows
/// of the loaded page (its title, its address, its `loadError`) comes later.
pub async fn wait_for_tabs(
    browser: &Browser,
    what: &str,
    ready: impl Fn(&TabList) -> bool,
) -> TabList {
    let until = std::time::Instant::now() + TABS_DEADLINE;
    loop {
        let request =
            BrowserRequest::parse("browser.tabs", &serde_json::json!({})).expect("a tabs request");
        let answer = browser
            .call(PageOwner::Person, PageAccess::Unrestricted, request)
            .await;
        let Ok(BrowserAnswer::Tabs(list)) = answer else {
            panic!("a list, not {answer:?}")
        };
        if ready(&list) {
            return list;
        }
        assert!(
            std::time::Instant::now() < until,
            "never {what}: {:?}",
            list.tabs
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Waits until the tab `id` shows `title`.
pub async fn title_becomes(browser: &Browser, id: &str, title: &str) -> TabList {
    wait_for_tabs(browser, &format!("{id} titled {title:?}"), |list| {
        list.tabs.iter().any(|t| t.id == id && t.title == title)
    })
    .await
}

/// Waits until the first tab is done loading with `want` as its `loadError`: a call answers
/// before the engine commits the document it leads to.
pub async fn load_error_becomes(browser: &Browser, want: Option<&str>) {
    wait_for_tabs(browser, &format!("a loadError of {want:?}"), |list| {
        list.tabs
            .first()
            .is_some_and(|t| !t.loading && t.load_error.as_deref() == want)
    })
    .await;
}
