//! The process slots: at most `max` `claude` processes at once, where `max` is read at each
//! start (a setting that changes applies to the next segment, without a restart).

use std::sync::{Arc, Mutex, PoisonError};
use tokio::sync::Notify;

/// Counts the running processes.
#[derive(Default)]
pub(crate) struct Slots {
    running: Mutex<usize>,
    freed: Notify,
}

/// A held slot; dropping it frees it.
pub(crate) struct Slot(Arc<Slots>);

impl Slots {
    /// Waits until fewer than `max` (at least 1) processes run, then takes a slot.
    pub async fn acquire(self: &Arc<Self>, max: usize) -> Slot {
        loop {
            let freed = self.freed.notified();
            tokio::pin!(freed);
            freed.as_mut().enable();
            {
                let mut running = self.running.lock().unwrap_or_else(PoisonError::into_inner);
                if *running < max.max(1) {
                    *running += 1;
                    return Slot(self.clone());
                }
            }
            freed.await;
        }
    }

    /// Processes running now.
    #[cfg(test)]
    pub fn running(&self) -> usize {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Drop for Slot {
    fn drop(&mut self) {
        let mut running = self
            .0
            .running
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *running = running.saturating_sub(1);
        drop(running);
        self.0.freed.notify_waiters();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    use tokio::time::timeout;

    const SHORT: Duration = Duration::from_millis(100);

    #[tokio::test]
    async fn a_start_past_the_limit_waits_for_a_slot() {
        let slots = Arc::new(Slots::default());
        let first = slots.acquire(1).await;
        assert!(timeout(SHORT, slots.acquire(1)).await.is_err());
        drop(first);
        let second = timeout(SHORT, slots.acquire(1))
            .await
            .expect("a slot is free");
        assert_eq!(slots.running(), 1);
        drop(second);
        assert_eq!(slots.running(), 0);
    }

    #[tokio::test]
    async fn a_raised_limit_lets_the_next_start_in() {
        let slots = Arc::new(Slots::default());
        let _first = slots.acquire(1).await;
        assert!(timeout(SHORT, slots.acquire(1)).await.is_err());
        let _second = timeout(SHORT, slots.acquire(2))
            .await
            .expect("the limit is 2 now");
        assert_eq!(slots.running(), 2);
    }

    #[tokio::test]
    async fn a_limit_of_zero_still_lets_one_run() {
        let slots = Arc::new(Slots::default());
        let _one = timeout(SHORT, slots.acquire(0))
            .await
            .expect("one always runs");
    }
}
