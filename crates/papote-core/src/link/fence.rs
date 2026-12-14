//! The fence on the work that reaches a link's server ([`super::registry::LinkRegistry`]'s
//! refreshes and calls) while the `mcpServers` experimental feature is off.
//!
//! The engine stops admitting work at the switch, but work admitted before it (a refresh a
//! turn's start handed to the server's hook, a call already sent) would go on and could make a
//! new session after the disconnect sweep ended them all. Closing the fence refuses new work and
//! aborts what runs, at once and synchronously: an aborted piece of work is never polled again,
//! so it reaches no server after [`WorkFence::close`] returns, and the sessions it may have made
//! are ended by the sweep that follows. Opening it lets work run again.

use super::ports::LinkError;
use crate::link_mcp::MCP_SERVERS_OFF;
use futures_util::future::{AbortHandle, Abortable};
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug)]
struct State {
    open: bool,
    /// How many times the fence was closed: what a [`Closed`] names.
    closes: u64,
    /// The work running, by a number of its own.
    running: HashMap<u64, AbortHandle>,
    next: u64,
}

/// One closing of a [`WorkFence`], answered by [`WorkFence::close`]. The sweep that follows a
/// closing runs in the background; a reopening (and a later closing) may come before it, so
/// it asks [`WorkFence::still_closed`] with this rather than closing the fence again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed(u64);

/// Open or closed, with the work running through it. Open when made: the server closes it at
/// its start when the feature is off.
#[derive(Debug)]
pub struct WorkFence {
    state: Mutex<State>,
}

impl Default for WorkFence {
    fn default() -> Self {
        Self {
            state: Mutex::new(State {
                open: true,
                closes: 0,
                running: HashMap::new(),
                next: 0,
            }),
        }
    }
}

/// Forgets a piece of work when it ends, finished or dropped.
struct Running<'a> {
    fence: &'a WorkFence,
    key: u64,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.fence.lock().running.remove(&self.key);
    }
}

impl WorkFence {
    fn lock(&self) -> MutexGuard<'_, State> {
        // A panic while holding it leaves a flag and handles, still usable.
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Refuses new work and aborts the work running: none of it reaches a server again.
    /// Answers this closing, for the sweep that follows it.
    pub fn close(&self) -> Closed {
        let mut state = self.lock();
        state.open = false;
        state.closes = state.closes.wrapping_add(1);
        for (_, handle) in state.running.drain() {
            handle.abort();
        }
        Closed(state.closes)
    }

    /// Lets work run again.
    pub fn open(&self) {
        self.lock().open = true;
    }

    /// Whether work may run now.
    pub fn is_open(&self) -> bool {
        self.lock().open
    }

    /// Whether the fence is still closed by `closed`: not opened since, nor closed again (the
    /// later closing has a sweep of its own).
    pub fn still_closed(&self, closed: Closed) -> bool {
        let state = self.lock();
        !state.open && state.closes == closed.0
    }

    /// Runs `work` unless the fence is closed, until it ends or the fence closes; refused
    /// either way with [`MCP_SERVERS_OFF`].
    pub async fn run<T>(
        &self,
        work: impl Future<Output = Result<T, LinkError>>,
    ) -> Result<T, LinkError> {
        let (handle, registration) = AbortHandle::new_pair();
        let key = {
            let mut state = self.lock();
            if !state.open {
                return Err(off());
            }
            let key = state.next;
            state.next = state.next.wrapping_add(1);
            state.running.insert(key, handle);
            key
        };
        let _running = Running { fence: self, key };
        Abortable::new(work, registration)
            .await
            .unwrap_or_else(|_| Err(off()))
    }
}

fn off() -> LinkError {
    LinkError::Refused(MCP_SERVERS_OFF.into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures_util::FutureExt;
    use futures_util::future::pending;

    #[test]
    fn closed_refuses_new_work_and_open_lets_it_run_again() {
        let fence = WorkFence::default();
        assert_eq!(fence.run(async { Ok(1) }).now_or_never(), Some(Ok(1)));
        fence.close();
        assert!(!fence.is_open());
        assert_eq!(fence.run(async { Ok(2) }).now_or_never(), Some(Err(off())));
        fence.open();
        assert_eq!(fence.run(async { Ok(3) }).now_or_never(), Some(Ok(3)));
    }

    #[test]
    fn closing_aborts_the_work_running() {
        let fence = WorkFence::default();
        let mut work = Box::pin(fence.run(pending::<Result<(), LinkError>>()));
        assert!(work.as_mut().now_or_never().is_none(), "still running");
        assert_eq!(fence.lock().running.len(), 1);
        fence.close();
        assert_eq!(work.now_or_never(), Some(Err(off())));
        assert!(fence.lock().running.is_empty());
    }

    #[test]
    fn a_closing_is_over_once_opened_or_closed_again() {
        let fence = WorkFence::default();
        let first = fence.close();
        assert!(fence.still_closed(first));
        fence.open();
        assert!(!fence.still_closed(first), "opened since");
        let second = fence.close();
        assert!(
            !fence.still_closed(first),
            "closed again: the later closing sweeps"
        );
        assert!(fence.still_closed(second));
    }
}
