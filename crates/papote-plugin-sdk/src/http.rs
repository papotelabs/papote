//! A GET over `wasi:http` (feature `http`; wiki: Plugin sandbox › `wasi:http`). The runner checks
//! the host of every request against `permissions.network`, resolves `secret:` header values and
//! does DNS and TLS; it does **not** follow redirects. A 3xx comes back as the response unless
//! [`Get::follow_redirects`] allows hops: each is then a new request, checked by the runner
//! again, and a hop to another origin drops the headers that carry a credential.
//!
//! A refusal reads as the runner wrote it, "refused by the Papote sandbox: …". The request is
//! sent in the component only (`Get::send`); natively a backend fakes its fetch. The rules of
//! the URLs and redirects are plain code, tested natively in this crate.

use std::time::Duration;

/// Headers as sent: each name in lowercase, its value as bytes.
type Headers = Vec<(String, Vec<u8>)>;

/// A GET to send: the URL, its headers and its bounds. Defaults: 10 s for each of connecting,
/// the first byte and between bytes; 1 MiB of body; no redirect followed.
#[derive(Debug, Clone)]
pub struct Get {
    url: String,
    headers: Headers,
    timeout: Duration,
    total: Option<Duration>,
    max_bytes: usize,
    redirects: u8,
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

impl Get {
    /// A GET of `url`, an `https://` or `http://` address.
    pub fn new(url: impl Into<String>) -> Get {
        Get {
            url: url.into(),
            headers: Vec::new(),
            timeout: Duration::from_secs(10),
            total: None,
            max_bytes: 1024 * 1024,
            redirects: 0,
        }
    }

    /// Adds a header. A value `secret:<plugin id>/<secret id>` is resolved by the runner, so the
    /// plugin never holds the secret.
    pub fn header(mut self, name: &str, value: impl AsRef<[u8]>) -> Get {
        self.headers
            .push((name.to_ascii_lowercase(), value.as_ref().to_vec()));
        self
    }

    /// How long connecting, the first byte, and each wait between bytes may take.
    pub fn timeout(mut self, timeout: Duration) -> Get {
        self.timeout = timeout;
        self
    }

    /// One budget for the whole request: every redirect hop and the reading of the body
    /// included. Each phase's wait is also cut to what is left of it, so the request ends
    /// within `total` (a plugin keeps it under the host's handler limit). None by default.
    pub fn total_timeout(mut self, total: Duration) -> Get {
        self.total = Some(total);
        self
    }

    /// The most body bytes taken; a larger answer is an error.
    pub fn max_bytes(mut self, max: usize) -> Get {
        self.max_bytes = max;
        self
    }

    /// Follows at most `hops` redirects (301, 302, 303, 307, 308), as GETs; none by default.
    /// A redirect from `https` to `http` is refused.
    pub fn follow_redirects(mut self, hops: u8) -> Get {
        self.redirects = hops;
        self
    }

    /// The URL.
    pub fn url(&self) -> &str {
        &self.url
    }
}

/// How long the next phase may wait: `timeout`, cut to what is left of the `total` budget after
/// `elapsed`. `None` when the budget is spent.
#[cfg(any(target_arch = "wasm32", test))]
fn phase_wait(timeout: Duration, total: Option<Duration>, elapsed: Duration) -> Option<Duration> {
    match total {
        None => Some(timeout),
        Some(total) => match total.checked_sub(elapsed) {
            Some(left) if !left.is_zero() => Some(timeout.min(left)),
            _ => None,
        },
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
/// `proxy-authorization`, `cookie`, or a `secret:` value). `https` to `http` is refused.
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

#[cfg(any(target_arch = "wasm32", test))]
fn is_credential(name: &str, value: &[u8]) -> bool {
    matches!(name, "authorization" | "proxy-authorization" | "cookie")
        || value.starts_with(b"secret:")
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
