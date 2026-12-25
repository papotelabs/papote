//! Rate limiting of failed credential checks (a session POST or a WebSocket handshake with a
//! wrong key or session), per client address and overall.
//!
//! After [`IP_FAILURES`] failures in a minute an address is refused (`429`) for a time that
//! starts at a minute and doubles each time it happens again, to an hour. [`GLOBAL_FAILURES`]
//! failures in a minute from all addresses answer every wrong credential with `429` for a
//! minute. A right credential (the access key or a live session) always passes, blocked address
//! or not: the person is never locked out by someone else's guesses; a wrong one keeps counting.
//! A socket already open is never touched: the limiter is asked at the door only.

use crate::proxy_range::Trusts;
use crate::sessions::NowFn;
use std::collections::HashMap;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// Failures from one address within [`WINDOW`] that start a block.
pub const IP_FAILURES: u32 = 5;
/// Failures from all addresses within [`WINDOW`] that start the global block.
pub const GLOBAL_FAILURES: u32 = 100;
/// The counting window.
pub const WINDOW: Duration = Duration::from_secs(60);
/// The first block of an address; each next one doubles.
pub const FIRST_BLOCK: Duration = Duration::from_secs(60);
/// The longest block of an address.
pub const MAX_BLOCK: Duration = Duration::from_secs(60 * 60);
/// A full quiet time like this, with no failure from an address, takes one step off its level (the
/// doubling of its blocks).
pub const QUIET_DECAY: Duration = Duration::from_secs(60 * 60);
/// How long the global block lasts.
pub const GLOBAL_BLOCK: Duration = Duration::from_secs(60);
/// Most addresses remembered; past it the oldest idle ones go, then new ones are only counted
/// in the global total.
pub const MAX_TRACKED: usize = 10_000;

/// What the limiter says at the door.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Door {
    /// Go on and check the credential.
    Open,
    /// This address is blocked; retry after this long.
    Blocked(Duration),
    /// The global block is on; retry after this long.
    KeyRefused(Duration),
}

impl Door {
    /// How long a wrong credential is told to wait: `None` while the door is open. A right
    /// credential passes whatever the door says; the door only decides how a wrong one is
    /// answered (429 with this wait, instead of 401).
    pub fn wait(self) -> Option<Duration> {
        match self {
            Self::Open => None,
            Self::Blocked(w) | Self::KeyRefused(w) => Some(w),
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct Tracked {
    window_start: Instant,
    failures: u32,
    blocked_until: Option<Instant>,
    /// How many blocks this address has had, for the doubling.
    level: u32,
    last_seen: Instant,
}

#[derive(Debug)]
struct State {
    by_ip: HashMap<IpAddr, Tracked>,
    global_start: Instant,
    global_failures: u32,
    global_until: Option<Instant>,
    /// When a scan for idle addresses found none: not before this can one go.
    scan_after: Option<Instant>,
    /// How many scans were made.
    scans: u64,
}

/// The limiter. Cheap to share behind an `Arc`.
pub struct RateLimiter {
    state: Mutex<State>,
    now: NowFn,
}

impl std::fmt::Debug for RateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RateLimiter")
    }
}

/// The key an address is counted under: an IPv6 address by its /64 (one subscriber holds the
/// whole prefix), an IPv4-mapped IPv6 address as the IPv4.
pub fn key_of(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
            Some(v4) => IpAddr::V4(v4),
            None => {
                let mut o = v6.octets();
                o[8..].fill(0);
                IpAddr::V6(Ipv6Addr::from(o))
            }
        },
        v4 => v4,
    }
}

/// The client behind a connection. `forwarded` is the `X-Forwarded-For` values joined with
/// commas. It is read only when `peer` is one of `trusted`; then the entries are read from the
/// right and the first one that is not itself a trusted proxy is the client. An entry that is
/// not an address ends the reading: the peer is returned (the proxy, so every client behind it
/// shares one count, which errs on the side of blocking).
pub fn client_ip<T: Trusts>(peer: IpAddr, forwarded: Option<&str>, trusted: &[T]) -> IpAddr {
    let Some(list) = forwarded.filter(|_| is_trusted(peer, trusted)) else {
        return peer;
    };
    for entry in list.rsplit(',') {
        let Some(ip) = forwarded_entry(entry) else {
            return peer;
        };
        if !is_trusted(ip, trusted) {
            return ip;
        }
    }
    peer
}

/// The address an `X-Forwarded-For` entry names: a bare address, or one with a port
/// (`1.2.3.4:5678`) or in brackets (`[2001:db8::1]`, `[2001:db8::1]:443`), as some load
/// balancers write it. `None` for anything else (`unknown`, garbage).
fn forwarded_entry(entry: &str) -> Option<IpAddr> {
    let entry = entry.trim();
    if let Ok(ip) = entry.parse::<IpAddr>() {
        return Some(ip);
    }
    let is_port = |p: &str| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit());
    if let Some(rest) = entry.strip_prefix('[') {
        let (inner, after) = rest.split_once(']')?;
        if !after.is_empty() && !after.strip_prefix(':').is_some_and(is_port) {
            return None;
        }
        return inner.parse::<Ipv6Addr>().ok().map(IpAddr::V6);
    }
    let (host, port) = entry.rsplit_once(':')?;
    if !is_port(port) {
        return None;
    }
    host.parse::<Ipv4Addr>().ok().map(IpAddr::V4)
}

/// Whether `ip` is one of the `trusted` proxies: an exact address (an IPv4-mapped IPv6 address is
/// the IPv4 one, never its /64: a neighbour in a proxy's prefix is no proxy) or a range.
pub fn is_trusted<T: Trusts>(ip: IpAddr, trusted: &[T]) -> bool {
    trusted.iter().any(|t| t.covers(ip))
}

impl RateLimiter {
    /// A limiter reading time from `now`.
    pub fn new(now: NowFn) -> Self {
        let start = now();
        Self {
            state: Mutex::new(State {
                by_ip: HashMap::new(),
                global_start: start,
                global_failures: 0,
                global_until: None,
                scan_after: None,
                scans: 0,
            }),
            now,
        }
    }

    /// Asked before a credential is looked at.
    pub fn door(&self, ip: IpAddr) -> Door {
        let now = (self.now)();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(until) = st.by_ip.get(&key_of(ip)).and_then(|t| t.blocked_until)
            && until > now
        {
            return Door::Blocked(until - now);
        }
        match st.global_until {
            Some(until) if until > now => Door::KeyRefused(until - now),
            Some(_) => {
                st.global_until = None;
                Door::Open
            }
            None => Door::Open,
        }
    }

    /// Notes a failed credential from `ip`. Returns the retry time when this failure started a
    /// block of that address (for the log: said once per block), else `None`.
    pub fn failure(&self, ip: IpAddr) -> Option<Duration> {
        self.record(ip, true)
    }

    /// Like [`RateLimiter::failure`] but counted for the address only, not in the global total:
    /// for a request that is crafted rather than a guess (it cannot be used to start the global
    /// block that slows everyone).
    pub fn failure_of_ip(&self, ip: IpAddr) -> Option<Duration> {
        self.record(ip, false)
    }

    fn record(&self, ip: IpAddr, global: bool) -> Option<Duration> {
        let now = (self.now)();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let key = key_of(ip);
        // A failure from an address already blocked counts for it, not in the global total: one
        // address alone must not be able to start the block that slows everyone.
        let blocked = st
            .by_ip
            .get(&key)
            .and_then(|t| t.blocked_until)
            .is_some_and(|u| u > now);
        if global && !blocked {
            if now.saturating_duration_since(st.global_start) >= WINDOW {
                st.global_start = now;
                st.global_failures = 0;
            }
            st.global_failures += 1;
            if st.global_failures >= GLOBAL_FAILURES && st.global_until.is_none_or(|u| u <= now) {
                st.global_until = Some(now + GLOBAL_BLOCK);
            }
        }
        if !st.by_ip.contains_key(&key) && st.by_ip.len() >= MAX_TRACKED {
            forget_idle(&mut st, now);
            if st.by_ip.len() >= MAX_TRACKED {
                return None; // full of blocked addresses: the global count still runs
            }
        }
        let t = st.by_ip.entry(key).or_insert(Tracked {
            window_start: now,
            failures: 0,
            blocked_until: None,
            level: 0,
            last_seen: now,
        });
        // `last_seen` is the last failure: each full quiet hour since takes a step off the level.
        let quiet_hours =
            now.saturating_duration_since(t.last_seen).as_secs() / QUIET_DECAY.as_secs();
        t.level = t
            .level
            .saturating_sub(u32::try_from(quiet_hours).unwrap_or(u32::MAX));
        t.last_seen = now;
        if now.saturating_duration_since(t.window_start) >= WINDOW {
            t.window_start = now;
            t.failures = 0;
        }
        t.failures += 1;
        if t.failures < IP_FAILURES {
            return None;
        }
        let wait = FIRST_BLOCK
            .saturating_mul(1u32.checked_shl(t.level.min(16)).unwrap_or(u32::MAX))
            .min(MAX_BLOCK);
        t.level = t.level.saturating_add(1);
        t.failures = 0;
        t.blocked_until = Some(now + wait);
        Some(wait)
    }

    /// Notes a good credential from `ip`: its failures in the window are forgotten (a block
    /// already running is not lifted, and its doubling stays).
    pub fn success(&self, ip: IpAddr) {
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(t) = st.by_ip.get_mut(&key_of(ip)) {
            t.failures = 0;
        }
    }

    /// How many times a full table was scanned for addresses to forget.
    pub fn scans(&self) -> u64 {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .scans
    }

    /// How many addresses are remembered.
    pub fn tracked(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .by_ip
            .len()
    }
}

/// Drops the addresses with no block running and nothing seen for a block's longest time. A scan
/// that finds none remembers when the first can go, and no scan is made before: a table full of
/// live addresses is not walked again for each failure from a new one.
fn forget_idle(st: &mut State, now: Instant) {
    if st.scan_after.is_some_and(|after| now < after) {
        return;
    }
    st.scans += 1;
    let before = st.by_ip.len();
    st.by_ip.retain(|_, t| {
        let blocked = t.blocked_until.is_some_and(|u| u > now);
        blocked || now.saturating_duration_since(t.last_seen) < MAX_BLOCK
    });
    st.scan_after = if st.by_ip.len() < before {
        None
    } else {
        // An entry only ever gets later (seen or blocked again), so this is the earliest.
        st.by_ip
            .values()
            .map(|t| {
                let quiet = t.last_seen + MAX_BLOCK;
                t.blocked_until.map_or(quiet, |u| u.max(quiet))
            })
            .min()
    };
}

#[cfg(test)]
#[path = "rate_limit_tests.rs"]
mod tests;
