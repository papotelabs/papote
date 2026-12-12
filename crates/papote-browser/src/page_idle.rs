//! A conversation's page closes after its own idle time ([`crate::PAGE_IDLE`]): the engine's
//! idle stop comes only when nothing at all uses the browser, so without this a conversation
//! left open but idle would keep its live tab as long as other conversations browse.
//!
//! The time counts from the later of the conversation's last call on its page (its start and
//! its end, [`Slot::used`]) and the end of the last stream that watched the page; while a
//! stream watches it (the person looks at it in the Browser tab), the page is in use. The
//! person's page is not swept: it follows the engine's idle stop.
//!
//! One sweep runs per engine client: it sleeps until the earliest page could be idle, closes
//! the pages that are, and ends with the client (the engine stopped, or a new one replaced it).

use crate::client::CdpClient;
use crate::page::lock;
use crate::popups::Openers;
use crate::screencast::Casts;
use crate::slot::Slot;
use papote_core::plugin::browser::PageOwner;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio::time::Instant;

/// Every owner's slot.
pub(crate) type Slots = Arc<Mutex<HashMap<PageOwner, Arc<tokio::sync::Mutex<Slot>>>>>;

/// Whether a stream watches an owner's page, and since when it does not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Watched {
    /// A stream watches it now.
    Now,
    /// The last stream stopped then.
    Ended(Instant),
    /// No stream watched it.
    Never,
}

/// When a page last used at `used` and watched as `watched` is idle after `idle`; `None` while
/// a stream watches it.
pub(crate) fn idle_at(used: Instant, watched: Watched, idle: Duration) -> Option<Instant> {
    let since = match watched {
        Watched::Now => return None,
        Watched::Ended(ended) => used.max(ended),
        Watched::Never => used,
    };
    Some(since + idle)
}

/// What the sweep reaches: the pages, their casts and the openers' watch.
pub(crate) struct Sweep {
    pub(crate) slots: Slots,
    pub(crate) casts: Arc<Casts>,
    pub(crate) openers: Openers,
    pub(crate) idle: Duration,
}

/// Aborts the sweep when the client it sweeps for is let go.
#[derive(Debug)]
pub(crate) struct Sweeper(JoinHandle<()>);

impl Drop for Sweeper {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Sweeps the conversations' pages of `client`'s engine until that engine is gone.
pub(crate) fn spawn(sweep: Sweep, client: CdpClient) -> Sweeper {
    Sweeper(tokio::spawn(async move {
        loop {
            let next = sweep.once().await;
            tokio::time::sleep_until(next).await;
            if client.is_closed() {
                return;
            }
        }
    }))
}

impl Sweep {
    /// Closes the conversations' pages idle now; answers when to look again. A page busy (a
    /// call, the person's list of pages) is waited for: a call's end counts as a use, and a
    /// skipped page would wait for the next look, up to a whole idle time late. One a stream
    /// watches is looked at again after a whole idle time, which comes no later than its idle
    /// time from the stream's end. A page used after this look began has its deadline after
    /// the next one.
    async fn once(&self) -> Instant {
        let mut next = Instant::now() + self.idle;
        let slots: Vec<_> = lock(&self.slots)
            .iter()
            .filter(|(owner, _)| matches!(owner, PageOwner::Conversation(_)))
            .map(|(owner, slot)| (owner.clone(), slot.clone()))
            .collect();
        for (owner, slot) in slots {
            let mut slot = slot.lock().await;
            if slot.open_page().is_none() {
                continue;
            }
            match idle_at(slot.used, self.casts.watched(&owner), self.idle) {
                Some(at) if at <= Instant::now() => {
                    if let Some(page) = slot.take_idle(self.idle) {
                        self.openers.remove(page.target());
                        // Dropping the page detaches it from its cast: a stream that comes
                        // later is told the page is not live.
                        page.close().await;
                    }
                }
                Some(at) => next = next.min(at),
                None => {}
            }
        }
        next
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: Duration = Duration::from_secs(600);

    #[test]
    fn an_unwatched_page_is_idle_an_idle_time_after_its_last_call() {
        let used = Instant::now();
        assert_eq!(idle_at(used, Watched::Never, IDLE), Some(used + IDLE));
    }

    #[test]
    fn a_watched_page_is_never_idle() {
        assert_eq!(idle_at(Instant::now(), Watched::Now, IDLE), None);
    }

    #[test]
    fn the_time_counts_from_the_later_of_the_last_call_and_the_streams_end() {
        let used = Instant::now();
        let ended = used + Duration::from_secs(120);
        assert_eq!(
            idle_at(used, Watched::Ended(ended), IDLE),
            Some(ended + IDLE)
        );
        let called = ended + Duration::from_secs(60);
        assert_eq!(
            idle_at(called, Watched::Ended(ended), IDLE),
            Some(called + IDLE)
        );
    }
}
