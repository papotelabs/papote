//! The log of connections refused for their credential, bounded in rate: any local process can
//! connect as fast as it likes, and the cap on connections not yet authenticated bounds how
//! many wait at once, not how many are refused a second. One line is written, then none for
//! [`EVERY`]; the next line after that says how many were refused in between.

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// The least time between two lines.
const EVERY: Duration = Duration::from_secs(10);

/// Every refusal of this process's proxies.
static REFUSALS: Refusals = Refusals::new();

/// Logs `what` (`refused a request without a valid credential`), unless a line was written
/// less than [`EVERY`] ago: then it is only counted.
pub(crate) fn refused(what: &str) {
    if let Some(quiet) = REFUSALS.allow(Instant::now()) {
        if quiet == 0 {
            eprintln!("papote-proxy: {what}");
        } else {
            eprintln!("papote-proxy: {what} ({quiet} more refused since the last line)");
        }
    }
}

/// When the last line was written and how many refusals were counted since.
struct Refusals(Mutex<(Option<Instant>, u64)>);

impl Refusals {
    const fn new() -> Self {
        Self(Mutex::new((None, 0)))
    }

    /// Whether a refusal at `now` is written, with the count of those not written since the
    /// last line; `None` when it is only counted.
    fn allow(&self, now: Instant) -> Option<u64> {
        let mut state = self.0.lock().unwrap_or_else(|p| p.into_inner());
        let (last, quiet) = &mut *state;
        match last {
            Some(at) if now.saturating_duration_since(*at) < EVERY => {
                *quiet += 1;
                None
            }
            _ => {
                *last = Some(now);
                Some(std::mem::take(quiet))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_flood_of_refusals_writes_a_line_per_interval_with_the_count() {
        let refusals = Refusals::new();
        let start = Instant::now();
        assert_eq!(refusals.allow(start), Some(0), "the first is written");
        for i in 1..1000 {
            let at = start + Duration::from_millis(i);
            assert_eq!(refusals.allow(at), None, "then only counted");
        }
        assert_eq!(refusals.allow(start + EVERY), Some(999));
        assert_eq!(refusals.allow(start + EVERY), None);
        assert_eq!(refusals.allow(start + 2 * EVERY), Some(1));
    }
}
