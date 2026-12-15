//! The wait after a failed `accept` in [`crate::serve`]: a lasting error (out of file handles)
//! fails every accept at once, so the loop waits before the next rather than spin and flood
//! the log.

use std::time::Duration;

/// How long to wait after a failed `accept`: 10 ms, doubling up to a second while it keeps
/// failing, back to 10 ms after one succeeds.
#[derive(Debug, Default)]
pub(crate) struct AcceptPause {
    failures: u32,
}

impl AcceptPause {
    const FIRST: Duration = Duration::from_millis(10);
    const LONGEST: Duration = Duration::from_secs(1);

    /// The wait before the next accept, one more failure counted.
    pub(crate) fn next(&mut self) -> Duration {
        let wait = Self::FIRST
            .saturating_mul(1 << self.failures.min(16))
            .min(Self::LONGEST);
        self.failures = self.failures.saturating_add(1);
        wait
    }

    /// An accept succeeded: the next failure waits the shortest again.
    pub(crate) fn reset(&mut self) {
        self.failures = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pause_after_failed_accepts_grows_to_a_second_and_resets() {
        let mut pause = AcceptPause::default();
        let waits: Vec<u128> = (0..9).map(|_| pause.next().as_millis()).collect();
        assert_eq!(waits, [10, 20, 40, 80, 160, 320, 640, 1000, 1000]);
        pause.reset();
        assert_eq!(pause.next(), Duration::from_millis(10));
    }
}
