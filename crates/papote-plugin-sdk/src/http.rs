//! A GET or a POST over `wasi:http` (feature `http`; wiki: Plugin sandbox › `wasi:http`). The
//! runner checks the host of every request against `permissions.network`, resolves `secret:`
//! header values and does DNS and TLS; it does **not** follow redirects. A 3xx comes back as the
//! response unless [`Get::follow_redirects`] allows hops: each is then a new request, checked by
//! the runner again, and a hop to another origin drops the headers that carry a credential. A
//! [`Post`] never follows one: its body and its credential go only where the plugin named.
//!
//! A refusal reads as the runner wrote it, "refused by the Papote sandbox: …". The request is
//! sent in the component only (`Get::send`, `Post::send`); natively a backend fakes its fetch.
//! The rules of the URLs, the headers and the redirects are plain code, tested natively in this
//! crate.
//!
//! # Design
//!
//! **Problem.** A plugin calling a web API (the git plugin opening a GitHub pull request) must
//! send a body and a token, yet the sandbox's rule is that a component never holds a secret.
//!
//! **Options weighed.** (a) A host tool per service (`github.create_pull_request`): no secret in
//! the plugin, but the host grows with every API. (b) Give the component the secret
//! (the runner's `secrets` import) and let it write the header: simplest, but the value then lives in the
//! component and any bug may leak it. (c) Keep the reference in the header and let the runner
//! put the value in at the last moment. Chosen: (c), with [`Post`] beside [`Get`] sharing its
//! builders.
//!
//! **Secret references.** A header value is resolved when it is a reference alone
//! (`secret:<plugin>/<id>`) or one after an authentication scheme and one space (`Bearer`,
//! `token`, `Basic`, any case), the word kept. Nothing else is a template: the secret is always
//! the whole value or the whole credential, never part of free text. The runner refuses another
//! plugin's secret and an undeclared one, and never shows the value in a report or an error.
//!
//! **Account references.** [`Get::account`] writes `Authorization: Bearer
//! account:<provider>/<key>`: the runner swaps it for the person's connected account's token,
//! only over https to one of the provider's API hosts (on each hop), only for an account granted
//! to the plugin; such a request needs no `network:` item. A `401` makes Papote renew the token,
//! and a [`Get`] is sent once more.
//!
//! **Contracts.**
//! - *Credential transport*: the runner sends a resolved secret only over TLS, or in clear to a
//!   loopback address (checked on the name, then on the address it resolved to); any other
//!   `http://` request carrying a reference is refused before the secret is read, nothing sent.
//! - *Redirects*: a [`Get`] follows only the hops it allows, each checked by the runner again;
//!   `https` to `http` is refused; to another origin every credential header is dropped
//!   (wider than what the runner resolves). A [`Post`] follows none: a 3xx is its response,
//!   so a body and a token never go anywhere the plugin did not name.
//! - *Timeouts*: [`Get::timeout`] bounds connecting (the lookup, TCP and the TLS handshake share
//!   that one budget in the runner), the first byte, and each wait between bytes;
//!   [`Get::total_timeout`] bounds the whole request, every hop and the body included.
//!
//! **Costs.** A plugin cannot sign a request with its secret (HMAC) nor build a credential from
//! parts, since it never sees the value; a service that needs that needs a host tool. A `POST`
//! that a server answers with a redirect is the plugin's to handle. Sending in clear to a remote
//! host with a secret is impossible by design, even on a trusted network.

use std::time::Duration;

/// Headers as sent: each name in lowercase, its value as bytes.
type Headers = Vec<(String, Vec<u8>)>;

/// What a [`Get`] and a [`Post`] share: the URL, the headers and the bounds.
#[derive(Debug, Clone)]
struct Parts {
    url: String,
    headers: Headers,
    timeout: Duration,
    total: Option<Duration>,
    max_bytes: usize,
}

impl Parts {
    fn new(url: String) -> Parts {
        Parts {
            url,
            headers: Vec::new(),
            timeout: Duration::from_secs(10),
            total: None,
            max_bytes: 1024 * 1024,
        }
    }
}

/// A GET to send: the URL, its headers and its bounds. Defaults: 10 s for each of connecting,
/// the first byte and between bytes; 1 MiB of body; no redirect followed.
#[derive(Debug, Clone)]
pub struct Get {
    parts: Parts,
    redirects: u8,
}

/// A POST to send: the URL, its headers, its body and its bounds, with a [`Get`]'s defaults and
/// an empty body. A redirect is never followed: a 3xx is the response.
///
/// ```
/// use papote_plugin_sdk::http::Post;
/// use serde_json::json;
///
/// let post = Post::new("https://api.github.com/repos/acme/app/pulls")
///     .header("Authorization", "Bearer secret:git/token")
///     .json(&json!({ "title": "Fix the build", "head": "fix", "base": "main" }));
/// assert_eq!(post.url(), "https://api.github.com/repos/acme/app/pulls");
/// // In the component: `let response = post.send()?;`
/// ```
#[derive(Debug, Clone)]
pub struct Post {
    parts: Parts,
    body: Vec<u8>,
}

/// The answer: the status, the headers and the whole body (at most [`Get::max_bytes`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Response {
    /// The HTTP status; a 3xx when redirects are not followed, or when the hops ran out.
    pub status: u16,
    /// Each header as it came, the names in lowercase.
    pub headers: Vec<(String, Vec<u8>)>,
    /// The body.
    pub body: Vec<u8>,
}

impl Response {
    /// The first value of the header `name` (any case), as text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .and_then(|(_, v)| std::str::from_utf8(v).ok())
    }
}

/// The builder methods a [`Get`] and a [`Post`] share, written once so they cannot drift.
macro_rules! shared_builders {
    ($request:ident) => {
        impl $request {
            /// Adds a header. A value `secret:<plugin id>/<secret id>` is resolved by the
            /// runner, so the plugin never holds the secret; so is one after a scheme word and
            /// one space, `Bearer secret:<plugin id>/<secret id>` (also `token` and `Basic`).
            pub fn header(mut self, name: &str, value: impl AsRef<[u8]>) -> $request {
                let header = (name.to_ascii_lowercase(), value.as_ref().to_vec());
                self.parts.headers.push(header);
                self
            }

            /// Sends the request as the person's connected account `account`
            /// (`google/me@gmail.com`, one `accounts::list` or `accounts::ensure` gives): writes
            /// `Authorization: Bearer account:<account>`, which the runner swaps for the
            /// account's token, only over https to one of the provider's API hosts, only for an
            /// account granted to the plugin. The plugin never holds the token.
            pub fn account(self, account: &str) -> $request {
                self.header("authorization", format!("Bearer account:{account}"))
            }

            /// How long connecting, the first byte, and each wait between bytes may take.
            pub fn timeout(mut self, timeout: Duration) -> $request {
                self.parts.timeout = timeout;
                self
            }

            /// One budget for the whole request: every redirect hop and the reading of the
            /// body included. Each phase's wait is also cut to what is left of it, so the
            /// request ends within `total` (a plugin keeps it under the host's handler limit).
            /// None by default.
            pub fn total_timeout(mut self, total: Duration) -> $request {
                self.parts.total = Some(total);
                self
            }

            /// The most bytes taken of the answer's body; a larger answer is an error.
            pub fn max_bytes(mut self, max: usize) -> $request {
                self.parts.max_bytes = max;
                self
            }

            /// The URL.
            pub fn url(&self) -> &str {
                &self.parts.url
            }
        }
    };
}

shared_builders!(Get);
shared_builders!(Post);

impl Get {
    /// A GET of `url`, an `https://` or `http://` address.
    pub fn new(url: impl Into<String>) -> Get {
        Get {
            parts: Parts::new(url.into()),
            redirects: 0,
        }
    }

    /// Follows at most `hops` redirects (301, 302, 303, 307, 308), as GETs; none by default.
    /// A redirect from `https` to `http` is refused.
    pub fn follow_redirects(mut self, hops: u8) -> Get {
        self.redirects = hops;
        self
    }
}

impl Post {
    /// A POST to `url`, an `https://` or `http://` address.
    pub fn new(url: impl Into<String>) -> Post {
        Post {
            parts: Parts::new(url.into()),
            body: Vec::new(),
        }
    }

    /// The body, sent as it is; its length is sent as `content-length`. Say what it is with a
    /// `content-type` header.
    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Post {
        self.body = body.into();
        self
    }

    /// `value` as the body, with `content-type: application/json` in place of any set before.
    pub fn json(mut self, value: &serde_json::Value) -> Post {
        self.parts
            .headers
            .retain(|(name, _)| name != "content-type");
        self.body = value.to_string().into_bytes();
        self.header("content-type", "application/json")
    }
}

/// A POST's headers as sent: the plugin's without a `content-length` of its own, then the
/// body's true length. The runner frames the body by it, and refuses a body of another length.
#[cfg(any(target_arch = "wasm32", test))]
fn with_length(headers: &[(String, Vec<u8>)], body: usize) -> Headers {
    let mut sent: Headers = headers
        .iter()
        .filter(|(name, _)| name != "content-length")
        .cloned()
        .collect();
    sent.push(("content-length".to_owned(), body.to_string().into_bytes()));
    sent
}

/// How long the next phase may wait: `timeout`, cut to what is left of the `total` budget after
/// `elapsed`. `None` when the budget is spent.
#[cfg(any(target_arch = "wasm32", test))]
fn phase_wait(timeout: Duration, total: Option<Duration>, elapsed: Duration) -> Option<Duration> {
    match total {
        None => Some(timeout),
        Some(total) => total_left(total, elapsed).map(|left| timeout.min(left)),
    }
}

/// What is left of the `total` budget after `elapsed`; `None` when it is spent. The wait for a
/// response's head is bounded by it, not by one phase's timeout: the runner times connecting and
/// the first byte apart, each up to a phase's timeout, so the two together could overrun `total`.
#[cfg(any(target_arch = "wasm32", test))]
fn total_left(total: Duration, elapsed: Duration) -> Option<Duration> {
    total.checked_sub(elapsed).filter(|left| !left.is_zero())
}

/// What [`upload`] writes a request's body to: `wasi:io`'s output stream in the component, a
/// fake in the tests. `Err(())` means the reader is gone.
#[cfg(any(target_arch = "wasm32", test))]
trait Sink {
    /// How many bytes may be written now; 0 until there is room again, or until a flush is done.
    fn room(&self) -> Result<u64, ()>;
    fn put(&self, bytes: &[u8]) -> Result<(), ()>;
    fn flush(&self) -> Result<(), ()>;
    /// Waits for room; false when the request's budget ran out first.
    fn wait(&self) -> bool;
}

/// How writing a request's body ended.
#[cfg(any(target_arch = "wasm32", test))]
#[derive(Debug, PartialEq, Eq)]
enum Upload {
    /// All of it written and flushed: the body may be ended.
    Written,
    /// The reader is gone (the runner refused the request, or the server answered without
    /// reading it): the response says which.
    ReaderGone,
    /// The budget ran out while the sink had no room: the request is to be dropped.
    OutOfTime,
}

/// Writes `bytes` to `sink` as it makes room, then flushes it. Every wait is [`Sink::wait`]'s,
/// so a server that stops reading cannot hold the request past its total budget.
#[cfg(any(target_arch = "wasm32", test))]
fn upload(sink: &impl Sink, bytes: &[u8]) -> Upload {
    let mut rest = bytes;
    let mut flushed = false;
    loop {
        match sink.room() {
            Err(()) => return Upload::ReaderGone,
            Ok(0) => {
                if !sink.wait() {
                    return Upload::OutOfTime;
                }
            }
            // A flush is done once there is room again.
            Ok(_) if flushed => return Upload::Written,
            Ok(_) if rest.is_empty() => {
                if sink.flush().is_err() {
                    return Upload::ReaderGone;
                }
                flushed = true;
            }
            Ok(room) => {
                let take = usize::try_from(room).unwrap_or(usize::MAX).min(rest.len());
                if sink.put(&rest[..take]).is_err() {
                    return Upload::ReaderGone;
                }
                rest = &rest[take..];
            }
        }
    }
}

/// Whether `status` is a redirect this module follows.
#[cfg(any(target_arch = "wasm32", test))]
fn is_redirect(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

/// `url` split into whether it is `https`, its authority (`host[:port]`) and its path with the
/// query (`/` when none); the fragment dropped.
#[cfg(any(target_arch = "wasm32", test))]
fn split(url: &str) -> Result<(bool, &str, &str), String> {
    let url = url.split('#').next().unwrap_or(url);
    let (https, rest) = if let Some(rest) = strip_scheme(url, "https://") {
        (true, rest)
    } else if let Some(rest) = strip_scheme(url, "http://") {
        (false, rest)
    } else {
        return Err(format!("not an http or https address: {url}"));
    };
    let at = rest.find(['/', '?']).unwrap_or(rest.len());
    let (authority, path) = rest.split_at(at);
    if authority.is_empty() {
        return Err(format!("no host in the address: {url}"));
    }
    Ok((https, authority, if path.is_empty() { "/" } else { path }))
}

#[cfg(any(target_arch = "wasm32", test))]
fn strip_scheme<'a>(url: &'a str, scheme: &str) -> Option<&'a str> {
    url.get(..scheme.len())
        .filter(|s| s.eq_ignore_ascii_case(scheme))
        .map(|_| &url[scheme.len()..])
}

/// Where a redirect from `base` to `location` (its `Location` header) leads, as a whole URL:
/// an absolute address, `//host/…`, `/path`, `?query` or a path relative to `base`'s folder.
#[cfg(any(target_arch = "wasm32", test))]
fn resolve(base: &str, location: &str) -> Result<String, String> {
    let location = location.trim();
    if split(location).is_ok() {
        return Ok(location.to_owned());
    }
    let (https, authority, path) = split(base)?;
    let scheme = if https { "https" } else { "http" };
    // A query-only base (`https://a.com?x=1`) has the root for its path: never "", which
    // would glue a relative location onto the host (`https://a.comnext`).
    let path_only = match path.split('?').next() {
        Some(p) if p.starts_with('/') => p,
        _ => "/",
    };
    Ok(if let Some(rest) = location.strip_prefix("//") {
        format!("{scheme}://{rest}")
    } else if location.starts_with('/') {
        format!("{scheme}://{authority}{location}")
    } else if location.starts_with('?') {
        format!("{scheme}://{authority}{path_only}{location}")
    } else {
        let folder = &path_only[..path_only.rfind('/').map_or(0, |i| i + 1)];
        format!("{scheme}://{authority}{folder}{location}")
    })
}

/// The next hop of a redirect from `from` to `location`, with the headers it may carry: to
/// another origin (scheme or authority), none that holds a credential (`authorization`,
/// `proxy-authorization`, `cookie`, or a value with a `secret:` reference in it). `https` to
/// `http` is refused.
#[cfg(any(target_arch = "wasm32", test))]
fn next_hop(
    from: &str,
    location: &str,
    headers: &[(String, Vec<u8>)],
) -> Result<(String, Headers), String> {
    let to = resolve(from, location)?;
    let (from_https, from_authority, _) = split(from)?;
    let (to_https, to_authority, _) = split(&to)?;
    if from_https && !to_https {
        return Err(format!(
            "a redirect from https to http is not followed: {to}"
        ));
    }
    let same = from_https == to_https && from_authority.eq_ignore_ascii_case(to_authority);
    let kept = headers
        .iter()
        .filter(|(name, value)| same || !is_credential(name, value))
        .cloned()
        .collect();
    Ok((to, kept))
}

/// Whether a header holds a credential: by its name, or by a `secret:` or `account:` reference
/// anywhere in its value. Wider than what the runner resolves (a reference alone, or after a
/// scheme word), so a form it comes to resolve later is not carried to another origin meanwhile.
#[cfg(any(target_arch = "wasm32", test))]
fn is_credential(name: &str, value: &[u8]) -> bool {
    const REFERENCES: [&[u8]; 2] = [b"secret:", b"account:"];
    matches!(name, "authorization" | "proxy-authorization" | "cookie")
        || REFERENCES
            .iter()
            .any(|r| value.windows(r.len()).any(|w| w == *r))
}

/// Whether `headers` carry an account reference, which the runner swaps for the account's
/// token: a `401` answer then makes Papote renew the token, and a GET is sent once more.
#[cfg(any(target_arch = "wasm32", test))]
fn uses_account(headers: &[(String, Vec<u8>)]) -> bool {
    const REFERENCE: &[u8] = b"account:";
    headers
        .iter()
        .any(|(_, v)| v.windows(REFERENCE.len()).any(|w| w == REFERENCE))
}

/// `timeout` in words: "10 s", or "1500 ms" when not whole seconds.
#[cfg(any(target_arch = "wasm32", test))]
fn duration_words(timeout: Duration) -> String {
    if timeout.subsec_millis() == 0 {
        format!("{} s", timeout.as_secs())
    } else {
        format!("{} ms", timeout.as_millis())
    }
}

#[cfg(target_arch = "wasm32")]
#[path = "http_send.rs"]
mod send;

#[cfg(test)]
#[path = "http_tests.rs"]
mod tests;
