//! What lets the person stop a turn the loop is running: a one-way flag futures can wait on,
//! and a race of a future against it. Plain std: the core has no runtime and does no IO.

use crate::choice::Choice;
use crate::ids::RunId;
use std::future::{Future, poll_fn};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

/// Raised once, never lowered. Every future waiting on it is woken when it is raised.
#[derive(Debug, Default)]
pub(super) struct Flag {
    raised: AtomicBool,
    wakers: Mutex<Vec<Waker>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // The list of wakers stays valid even if a holder panicked.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Flag {
    /// Raises the flag and wakes its waiters. `true` when this call raised it, `false` when it
    /// was raised already.
    pub fn raise(&self) -> bool {
        let was = self.raised.swap(true, Ordering::SeqCst);
        let wakers = std::mem::take(&mut *lock(&self.wakers));
        for waker in wakers {
            waker.wake();
        }
        !was
    }

    /// Whether it was raised.
    pub fn is_raised(&self) -> bool {
        self.raised.load(Ordering::SeqCst)
    }

    /// Ready once raised; otherwise registers the task to be woken by [`Flag::raise`].
    fn poll_raised(&self, cx: &mut Context<'_>) -> Poll<()> {
        if self.is_raised() {
            return Poll::Ready(());
        }
        {
            let mut wakers = lock(&self.wakers);
            if !wakers.iter().any(|w| w.will_wake(cx.waker())) {
                wakers.push(cx.waker().clone());
            }
        }
        // Raised between the first check and the registration: do not miss it.
        if self.is_raised() {
            Poll::Ready(())
        } else {
            Poll::Pending
        }
    }

    /// Waits until the flag is raised.
    pub async fn wait(&self) {
        poll_fn(|cx| self.poll_raised(cx)).await;
    }
}

/// Runs `fut` until it finishes (`Some`) or `flag` is raised (`None`, and `fut` is dropped:
/// a provider request in flight is cancelled by dropping it).
pub(super) async fn race<F: Future>(flag: &Flag, fut: F) -> Option<F::Output> {
    let mut fut = pin!(fut);
    poll_fn(|cx| {
        if flag.poll_raised(cx).is_ready() {
            return Poll::Ready(None);
        }
        fut.as_mut().poll(cx).map(Some)
    })
    .await
}

/// The signals between [`super::Engine::drive`] running a turn and [`super::Engine::stop`].
#[derive(Debug)]
pub(super) struct RunSignals {
    /// The turn being driven.
    pub run: RunId,
    /// Raised by `stop`: the loop ends the turn at its next await.
    pub stop: Flag,
    /// Raised before [`RunSignals::stop`] when the server stops ([`super::Engine::shutdown`]):
    /// the loop then leaves the turn running, for [`super::Engine::recover`] to mark
    /// interrupted (resumable), rather than ending it as stopped by the person.
    pub interrupt: Flag,
    /// Raised when the loop let go of the conversation, so `stop` can finish the job.
    pub ended: Flag,
    /// The PAME changes made while the loop runs (`conversation.choose`).
    choice: Mutex<ChoiceSlot>,
}

/// The latest PAME change made while the loop runs. Kept (not taken) by each save of the
/// loop, so a later change builds on it; closed once the loop is done saving.
#[derive(Debug, Default)]
struct ChoiceSlot {
    closed: bool,
    latest: Option<Choice>,
}

impl RunSignals {
    pub fn new(run: RunId) -> Self {
        Self {
            run,
            stop: Flag::default(),
            interrupt: Flag::default(),
            ended: Flag::default(),
            choice: Mutex::default(),
        }
    }

    /// The latest change made while the loop runs, if any.
    pub fn latest_choice(&self) -> Option<Choice> {
        lock(&self.choice).latest.clone()
    }

    /// Runs `change` on the latest change (`None`: none yet) under the slot's lock and keeps
    /// its result. `None` once the loop is done saving: the caller retries on its own.
    pub fn change_choice<E>(
        &self,
        change: impl FnOnce(Option<&Choice>) -> Result<Choice, E>,
    ) -> Option<Result<Choice, E>> {
        let mut slot = lock(&self.choice);
        if slot.closed {
            return None;
        }
        let next = change(slot.latest.as_ref());
        if let Ok(choice) = &next {
            slot.latest = Some(choice.clone());
        }
        Some(next)
    }

    /// Closes the slot and returns the latest change, for the loop's last save.
    pub fn close_choice(&self) -> Option<Choice> {
        let mut slot = lock(&self.choice);
        slot.closed = true;
        slot.latest.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fakes::block_on;

    #[test]
    fn race_returns_none_when_the_flag_is_raised_first() {
        let flag = Flag::default();
        flag.raise();
        assert_eq!(block_on(race(&flag, async { 1 })), None);
        let open = Flag::default();
        assert_eq!(block_on(race(&open, async { 1 })), Some(1));
        block_on(flag.wait());
    }
}
