//! The bell entries this backend raises (`notice`): a job that failed in the background, found by
//! the `jobs` timer, and the engine that stops answering. The shell shows a `notice` as a toast too,
//! so the tab does not tell a job its notice told: one toast either way. Papote drops a plugin's
//! notice sent within 5 s of its last one, or with the title of one of the last 10 minutes
//! (`Outbox::notice`); this keeps the same count, a little wider, so a notice that would be dropped
//! is not sent, and its job is left for the tab to tell (`noticed` stays false).

use papote_plugin_sdk::Outbox;

/// Papote's least time between two notices of a plugin, and a second more.
const GAP_MS: u64 = 6_000;
/// Papote's time before it lets the same title through again, and a minute more.
const REPEAT_MS: u64 = 11 * 60_000;

/// The notices sent: the last one's time and the titles of the last minutes.
#[derive(Debug, Default)]
pub struct Notices {
    last: Option<u64>,
    titles: Vec<(u64, String)>,
}

impl Notices {
    /// Sends `title` (`body` under it) at `now_ms` unless Papote would drop it; answers whether
    /// it went.
    pub fn send(&mut self, out: &mut Outbox, now_ms: u64, title: &str, body: Option<&str>) -> bool {
        if self.last.is_some_and(|at| now_ms.saturating_sub(at) < GAP_MS) {
            return false;
        }
        self.titles.retain(|(at, _)| now_ms.saturating_sub(*at) < REPEAT_MS);
        if self.titles.iter().any(|(_, told)| told == title) {
            return false;
        }
        self.last = Some(now_ms);
        self.titles.push((now_ms, title.to_owned()));
        out.notice(title, body);
        true
    }
}
