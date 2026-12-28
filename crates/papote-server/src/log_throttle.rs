//! Log lines an outsider can make at will (a refused handshake, a bad `Host`, a malformed head)
//! are written at most once per reason in a period (per reason and client address, for the ones
//! that name one: one attacker's refusals must not hide another's); the ones left out are
//! counted and the count is said with the next line of that reason.

use crate::rate_limit::key_of;
use crate::sessions::NowFn;
use std::collections::HashMap;
use std::hash::Hash;
use std::net::IpAddr;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The period of one line per reason.
pub const LOG_GAP: Duration = Duration::from_secs(10);

/// Where the lines go.
pub type Sink = Arc<dyn Fn(&str) + Send + Sync>;

struct Slot {
    last: Instant,
    suppressed: u64,
}

/// Most (reason, client) pairs kept at once.
pub const MAX_CLIENTS: usize = 1024;

#[derive(Default)]
struct Slots {
    by_reason: HashMap<&'static str, Slot>,
    by_client: HashMap<(&'static str, IpAddr), Slot>,
}

/// At most one line per reason (and client, for the lines that name one) in a period.
pub struct LogThrottle {
    now: NowFn,
    gap: Duration,
    sink: Sink,
    slots: Mutex<Slots>,
}

impl LogThrottle {
    /// Lines of the server's standard error.
    pub fn stderr(now: NowFn, gap: Duration) -> Self {
        Self::new(now, gap, Arc::new(|line| eprintln!("{line}")))
    }

    /// Lines sent to `sink`.
    pub fn new(now: NowFn, gap: Duration, sink: Sink) -> Self {
        Self {
            now,
            gap,
            sink,
            slots: Mutex::new(Slots::default()),
        }
    }

    /// Writes `line` unless one of `reason` was written less than a period ago; then it is only
    /// counted. The next line written for `reason` says how many were left out.
    pub fn log(&self, reason: &'static str, line: impl FnOnce() -> String) {
        if let Some(text) = self.line(reason, line) {
            (self.sink)(&text);
        }
    }

    /// The text to write for `reason` now, or `None` when it is left out.
    pub fn line(&self, reason: &'static str, line: impl FnOnce() -> String) -> Option<String> {
        let now = (self.now)();
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        let left_out = admit(&mut slots.by_reason, reason, now, self.gap)?;
        Some(self.said(line(), left_out))
    }

    /// Like [`LogThrottle::log`], but one client's lines do not hide another's: throttled per
    /// reason and client (an IPv6 address by its /64, as the rate limiter counts it).
    pub fn log_from(&self, reason: &'static str, ip: IpAddr, line: impl FnOnce() -> String) {
        if let Some(text) = self.line_from(reason, ip, line) {
            (self.sink)(&text);
        }
    }

    /// The text to write for `reason` from `ip` now, or `None` when it is left out. At most
    /// [`MAX_CLIENTS`] clients are kept: when they are all kept, those past the period go; when
    /// none is, a client with no entry is throttled with the others, under its reason alone.
    pub fn line_from(
        &self,
        reason: &'static str,
        ip: IpAddr,
        line: impl FnOnce() -> String,
    ) -> Option<String> {
        let now = (self.now)();
        let key = (reason, key_of(ip));
        let mut slots = self.slots.lock().unwrap_or_else(PoisonError::into_inner);
        if !slots.by_client.contains_key(&key) && slots.by_client.len() >= MAX_CLIENTS {
            let gap = self.gap;
            slots
                .by_client
                .retain(|_, s| now.saturating_duration_since(s.last) < gap);
            if slots.by_client.len() >= MAX_CLIENTS {
                let left_out = admit(&mut slots.by_reason, reason, now, self.gap)?;
                return Some(self.said(line(), left_out));
            }
        }
        let left_out = admit(&mut slots.by_client, key, now, self.gap)?;
        Some(self.said(line(), left_out))
    }

    /// `text`, with how many similar lines were left out since the last one.
    fn said(&self, mut text: String, left_out: u64) -> String {
        if left_out > 0 {
            text.push_str(&format!(
                " ({left_out} similar line{} left out in the last {}s)",
                if left_out == 1 { "" } else { "s" },
                self.gap.as_secs()
            ));
        }
        text
    }
}

/// Whether a line of `key` is written now: `None` when it is left out (counted), else how many
/// were left out since the last one written.
fn admit<K: Hash + Eq>(
    slots: &mut HashMap<K, Slot>,
    key: K,
    now: Instant,
    gap: Duration,
) -> Option<u64> {
    if let Some(slot) = slots.get_mut(&key)
        && now.saturating_duration_since(slot.last) < gap
    {
        slot.suppressed += 1;
        return None;
    }
    let new = Slot {
        last: now,
        suppressed: 0,
    };
    Some(slots.insert(key, new).map_or(0, |old| old.suppressed))
}

#[cfg(test)]
#[path = "log_throttle_tests.rs"]
mod tests;
