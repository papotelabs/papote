//! When the person last typed in a page (their keys relayed over the stream, [`crate::relay`]):
//! what lets an agent's action give way to them. **The person wins**: while they typed in the
//! page within [`PERSON_TYPING`], the agent's `type`, `press` or `click` fails, on their field or
//! any other (its focus would take the person's next keys), with a message that says why, and
//! the agent may try again. It is checked again right before each focus, key and text.

use crate::page::lock;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// How long after the person's last key an agent's action on the focused field gives way.
pub(crate) const PERSON_TYPING: Duration = Duration::from_secs(3);

/// The person's last keystroke in one page. Cheap to clone; clones share it.
#[derive(Debug, Clone, Default)]
pub(crate) struct PersonTyping(Arc<Mutex<Option<Instant>>>);

impl PersonTyping {
    /// The person pressed a key or typed text now.
    pub(crate) fn mark(&self) {
        *lock(&self.0) = Some(Instant::now());
    }

    /// Whether they did within `window`.
    pub(crate) fn within(&self, window: Duration) -> bool {
        lock(&self.0).is_some_and(|at| at.elapsed() < window)
    }
}

/// The failure an agent's action gets when the person is typing in `place`.
pub(crate) fn person_is_typing(place: &str) -> papote_core::plugin::browser::BrowserFailure {
    papote_core::plugin::browser::BrowserFailure::Failed(format!(
        "the person is typing in {place} right now: this action was paused so as not to overwrite \
         what they type nor take their keys (the person wins); try again in a few seconds"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_keystroke_counts_until_its_window_ends() {
        let typing = PersonTyping::default();
        assert!(!typing.within(Duration::from_secs(60)), "nobody typed yet");
        typing.mark();
        assert!(typing.within(Duration::from_secs(60)));
        assert!(
            !typing.within(Duration::ZERO),
            "a window of nothing holds nothing"
        );
        assert!(
            typing.clone().within(Duration::from_secs(60)),
            "clones share it"
        );
    }

    #[test]
    fn the_failure_says_who_wins_and_that_a_retry_may_work() {
        let why = person_is_typing("input #name").to_string();
        assert!(
            why.contains("input #name") && why.contains("person wins"),
            "{why}"
        );
        assert!(why.contains("try again"), "{why}");
    }
}
