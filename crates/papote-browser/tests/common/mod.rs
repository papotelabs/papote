//! What the real-engine tests share: a local site served on 127.0.0.1 and the browser on a
//! fresh profile.

// Each test binary uses its own part of this module.
#![allow(dead_code)]

use papote_browser::{Browser, BrowserError, BrowserService, EngineConfig};
use papote_core::plugin::browser::{OriginRules, PageAccess, PageOwner};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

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
        PageOwner::Person => PageAccess::Unrestricted,
        PageOwner::Conversation(_) => PageAccess::Limited(OriginRules::default()),
    }
}

/// An address on 127.0.0.1 where nothing listens: a port taken, then let go.
pub async fn dead_address() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("a port");
    format!("http://{}", listener.local_addr().expect("an address"))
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

/// The browser on a fresh profile in `data`, or `None` when this machine has no browser and is
/// not Windows.
pub async fn browser(data: &tempfile::TempDir) -> Option<Browser> {
    browser_of(EngineConfig::new(data.path())).await
}

/// The browser on `config`, as [`browser`].
pub async fn browser_of(config: EngineConfig) -> Option<Browser> {
    let service = BrowserService::new(config);
    match service.start().await {
        Ok(info) => println!("engine: {} ({})", info.browser, info.product),
        Err(e @ BrowserError::NotFound { .. }) if !cfg!(windows) => {
            println!("skipped: {e}");
            return None;
        }
        Err(e) => panic!("the engine did not start: {e}"),
    }
    Some(Browser::new(service))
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
