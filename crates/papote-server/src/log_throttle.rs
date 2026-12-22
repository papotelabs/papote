//! Log lines an outsider can make at will (a refused handshake, a bad `Host`, a malformed head)
//! are written at most once per reason in a period; the ones left out are counted and the count
//! is said with the next line of that reason.

use crate::sessions::NowFn;
use std::collections::HashMap;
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

/// At most one line per reason in a period.
pub struct LogThrottle {
    now: NowFn,
    gap: Duration,
    sink: Sink,
    slots: Mutex<HashMap<&'static str, Slot>>,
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
            slots: Mutex::new(HashMap::new()),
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
        if let Some(slot) = slots.get_mut(reason)
            && now.saturating_duration_since(slot.last) < self.gap
        {
            slot.suppressed += 1;
            return None;
        }
        let new = Slot {
            last: now,
            suppressed: 0,
        };
        let left_out = slots.insert(reason, new).map_or(0, |old| old.suppressed);
        let mut text = line();
        if left_out > 0 {
            text.push_str(&format!(
                " ({left_out} similar line{} left out in the last {}s)",
                if left_out == 1 { "" } else { "s" },
                self.gap.as_secs()
            ));
        }
        Some(text)
    }
}

#[cfg(test)]
#[path = "log_throttle_tests.rs"]
mod tests;
