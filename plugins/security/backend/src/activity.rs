//! What Security tells the tray at the end of Papote's status bar (`papote_plugin_sdk::background`),
//! besides each running scanner (`jobs/shown.rs`): the scanners image being built, and the Git
//! history being read for tokens.
//!
//! The history is read in parts, across the tab's ticks or within one `scan` (`history.rs`), so
//! its activity is kept here between calls rather than in a local: [`history`] begins it when a
//! pass is under way, says how far it is, and ends it when the pass is read or nothing reads on.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use papote_plugin_sdk::background::{BackgroundActivity, BackgroundBegin};

/// The scanners image being built, shown until the value is dropped. No estimate: an image is
/// built once per Dockerfile, so no earlier build says how long this one takes.
pub fn image_build() -> BackgroundActivity {
    BackgroundBegin::new("Building the scanners image").key("image").detail("The first time takes several minutes").start()
}

/// The least time between two reports of how far the history read is.
const REPORT_GAP: Duration = Duration::from_millis(500);

/// The history read shown now.
struct Reading {
    activity: BackgroundActivity,
    /// When it was first shown and how many commits were read by then: the rate the estimate
    /// is worked out from.
    since: (Instant, usize),
    reported: Instant,
}

thread_local! {
    static HISTORY: RefCell<Option<Reading>> = const { RefCell::new(None) };
}

/// How long the commits `left` take at the rate `done` were read in `elapsed`; None before any.
fn remaining_ms(elapsed: Duration, done: usize, left: usize) -> Option<u64> {
    let ms = elapsed.as_millis().saturating_mul(left as u128).checked_div(done as u128)?;
    u64::try_from(ms).ok()
}

/// Says how far the history read is: `(read, total)` commits of the pass under way
/// (`history::progress`), None when none is under way or nothing reads on, which ends it.
pub fn history(progress: Option<(usize, usize)>) {
    HISTORY.with_borrow_mut(|shown| {
        let Some((read, total)) = progress.filter(|(read, total)| read < total) else {
            *shown = None;
            return;
        };
        let now = Instant::now();
        let fraction = read as f64 / total as f64;
        let detail = format!("{read} of {total} commits");
        match shown {
            None => {
                let activity = BackgroundBegin::new("Reading the Git history").key("history").detail(detail).progress(fraction).start();
                *shown = Some(Reading { activity, since: (now, read), reported: now });
            }
            Some(reading) if now.duration_since(reading.reported) >= REPORT_GAP => {
                reading.reported = now;
                reading.activity.set_progress(fraction);
                reading.activity.set_detail(Some(&detail));
                let (began, read_then) = reading.since;
                reading.activity.set_expected_ms(remaining_ms(now.duration_since(began), read.saturating_sub(read_then), total - read));
            }
            Some(_) => {}
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_follows_the_rate_so_far() {
        assert_eq!(remaining_ms(Duration::from_secs(2), 100, 400), Some(8_000));
        assert_eq!(remaining_ms(Duration::from_secs(2), 0, 400), None, "nothing read yet: no rate");
        assert_eq!(remaining_ms(Duration::from_secs(2), 100, 0), Some(0));
    }
}
