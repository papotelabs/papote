//! The public IP: what the lookup thread keeps between lookups, when it looks up next, and how
//! the answer and the proxy variable are read. No network here; `lookup.rs` makes the request.
//!
//! The view's part of `addresses` ([`Lookup::report`]), times in Unix seconds:
//! - `{ "state": "off" }`: `publicIp` is off; no request is made.
//! - `{ "state": "on" }`: on, before the first answer.
//! - `{ "state": "on", "address", "checkedAt", "lastGoodAt" }`: the last lookup succeeded.
//! - `{ "state": "unavailable", "address"?, "lastGoodAt"?, "checkedAt", "error" }`: the last
//!   lookup failed; the last good address is kept, with its time.

use serde_json::{Map, Value, json};
use std::net::Ipv4Addr;

/// The wait after a first failure, in seconds; it doubles with each failure that follows, up
/// to the refresh interval.
pub const BACKOFF_FIRST: u64 = 60;

/// The lookups' outcome so far.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct Lookup {
    /// The last address read, and when.
    last_good: Option<(Ipv4Addr, u64)>,
    /// When the last lookup ended, failed or not.
    checked_at: Option<u64>,
    /// Why the last lookup failed; `None` when it succeeded.
    error: Option<String>,
    /// Failures in a row.
    failures: u32,
}

impl Lookup {
    /// When to look up next (Unix seconds; 0 is now), or `None` while `on` is false. `refresh`
    /// is the interval between lookups that succeed, in seconds.
    pub fn next(&self, on: bool, refresh: u64) -> Option<u64> {
        if !on {
            return None;
        }
        Some(self.checked_at.map_or(0, |t| t + self.wait(refresh)))
    }

    /// The wait after the last lookup: `refresh` after a success, else the backoff.
    fn wait(&self, refresh: u64) -> u64 {
        if self.failures == 0 {
            return refresh;
        }
        let doublings = (self.failures - 1).min(16);
        (BACKOFF_FIRST << doublings).min(refresh)
    }

    /// Keeps a lookup's outcome, ended at `now`.
    pub fn record(&mut self, outcome: Result<Ipv4Addr, String>, now: u64) {
        self.checked_at = Some(now);
        match outcome {
            Ok(address) => {
                self.last_good = Some((address, now));
                self.error = None;
                self.failures = 0;
            }
            Err(why) => {
                self.error = Some(why);
                self.failures = self.failures.saturating_add(1);
            }
        }
    }

    /// The `publicIp` part of `addresses`.
    pub fn report(&self, on: bool) -> Value {
        if !on {
            return json!({ "state": "off" });
        }
        let mut out = Map::new();
        let state = if self.error.is_some() {
            "unavailable"
        } else {
            "on"
        };
        out.insert("state".into(), state.into());
        if let Some((address, at)) = self.last_good {
            out.insert("address".into(), address.to_string().into());
            out.insert("lastGoodAt".into(), at.into());
        }
        if let Some(at) = self.checked_at {
            out.insert("checkedAt".into(), at.into());
        }
        if let Some(why) = &self.error {
            out.insert("error".into(), why.clone().into());
        }
        Value::Object(out)
    }
}

/// The address in ipify's plain-text answer: one dotted IPv4 address, nothing else (surrounding
/// white space aside). Refuses an address no host on the internet could have.
pub fn parse_answer(body: &str) -> Result<Ipv4Addr, String> {
    let text = body.trim();
    let address: Ipv4Addr = text
        .parse()
        .map_err(|_| format!("the answer is not an IPv4 address: {:?}", clip(text)))?;
    if address.is_unspecified()
        || address.is_loopback()
        || address.is_broadcast()
        || address.is_multicast()
    {
        return Err(format!("the answer is not a public address: {address}"));
    }
    Ok(address)
}

/// The first 40 characters of `text`, for an error.
fn clip(text: &str) -> String {
    text.chars().take(40).collect()
}

/// The proxy to send the request through: `HTTPS_PROXY`, else `HTTP_PROXY` (lowercase twins
/// too), as `get` reads the environment. Only an `http://` proxy counts (Papote's speaks HTTP
/// `CONNECT`); anything else, or nothing, means connecting directly.
pub fn proxy_url(get: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"]
        .into_iter()
        .filter_map(get)
        .map(|v| v.trim().to_owned())
        .find(|v| !v.is_empty())
        .filter(|v| v.len() > 7 && v[..7].eq_ignore_ascii_case("http://"))
}

/// `text` with the proxy's password, if any, masked: an error may quote the proxy's address.
pub fn scrub(text: &str, password: Option<&str>) -> String {
    match password.filter(|p| !p.is_empty()) {
        Some(p) => text.replace(p, "***"),
        None => text.to_owned(),
    }
}

#[cfg(test)]
#[path = "public_ip_tests.rs"]
mod tests;
