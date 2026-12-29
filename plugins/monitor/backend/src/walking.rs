//! The disk walk in the tray at the end of Papote's status bar, through the SDK's `background`
//! module: this backend is native, so `main` gives the SDK its stdout once
//! (`background::send_on_stdout`) and each change is one line of it, written from the disk
//! thread. The walk reads every folder of Papote's storage and of the workspaces' worktrees,
//! every 10 minutes, on a thread nobody sees.
//!
//! Shown only when it is worth reading: the first walk (how long it takes is not known yet, and
//! it is the one that finds the disk's cache cold), then each walk whose last one took
//! [`WORTH_SHOWING`] or more, with that duration as its estimate. The activity ends when
//! dropped, however the walk ends.

use papote_plugin_sdk::background::{BackgroundActivity, BackgroundBegin};
use std::time::Duration;

/// A walk whose last one was shorter is not shown: it is over before anyone could read it.
pub const WORTH_SHOWING: Duration = Duration::from_secs(2);

/// The walk's name among Monitor's activities: one walk at a time.
const ID: &str = "disk-walk";

/// Shows the walk about to start, when it is worth it: `last` is how long the one before took
/// (None for the first). In the tray until what it returns is dropped.
pub fn begin(last: Option<Duration>) -> Option<BackgroundActivity> {
    if last.is_some_and(|took| took < WORTH_SHOWING) {
        return None;
    }
    let mut begin = BackgroundBegin::new("Measuring Papote's storage").key(ID);
    if let Some(took) = last {
        begin = begin.expected_ms(u64::try_from(took.as_millis()).unwrap_or(u64::MAX));
    }
    Some(begin.start())
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_plugin_sdk::background::take_sent;
    use serde_json::{Value, json};

    /// What was sent on this thread since the last read (no sender is set in a test).
    fn written() -> Vec<Value> {
        take_sent()
            .iter()
            .map(|line| serde_json::from_str(line).expect("a JSON line"))
            .collect()
    }

    #[test]
    fn the_first_walk_is_shown_with_no_estimate_and_ended_when_dropped() {
        written();
        let shown = begin(None);
        assert_eq!(
            written(),
            [
                json!({ "jsonrpc": "2.0", "method": "background.begin", "params": {
                "id": "disk-walk", "label": "Measuring Papote's storage" } })
            ]
        );
        drop(shown);
        assert_eq!(
            written(),
            [
                json!({ "jsonrpc": "2.0", "method": "background.end", "params": { "id": "disk-walk" } })
            ]
        );
    }

    #[test]
    fn a_long_walk_gives_the_next_its_estimate_and_a_short_one_is_not_shown() {
        written();
        drop(begin(Some(Duration::from_millis(3_500))));
        let long = written();
        assert_eq!(long.len(), 2, "{long:?}");
        assert_eq!(
            long[0]["params"]["estimate"],
            json!({ "remainingMs": 3_500 })
        );
        assert!(begin(Some(Duration::from_millis(1_999))).is_none());
        assert!(written().is_empty(), "nothing written for a walk not shown");
        assert!(begin(Some(WORTH_SHOWING)).is_some());
    }

    #[test]
    fn a_walk_that_fails_on_the_way_still_ends() {
        written();
        let failed = std::panic::catch_unwind(|| {
            let _shown = begin(None);
            panic!("the walk failed");
        });
        assert!(failed.is_err());
        let methods: Vec<String> = written()
            .iter()
            .map(|m| m["method"].as_str().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(methods, ["background.begin", "background.end"]);
    }
}
