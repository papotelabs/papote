//! How many sessions a registry holds, running and ended, as a `watch` (wiki: Terminal plugin,
//! the status item "N terminals running"). The plugin's status item cannot ask the core
//! (`terminal.*` needs a caller, and a status refresh has none), so the host forwards each
//! change to the plugin; a `watch` merges a burst (a `close_all`) into its last value.
//!
//! Recounted under the registry's lock, after each change of its map (a creation, a close, a
//! `close_all`), and by a small task per session once its program exits by itself. A recount
//! that finds the same counts sends nothing.

use super::{Held, Session, SessionState, TerminalSessionId};
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, Weak};
use tokio::sync::watch;

/// The sessions of a registry by state. A closed session is in neither: it is forgotten.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct SessionCounts {
    /// Sessions whose program runs.
    pub running: usize,
    /// Sessions whose program has exited and that are not closed yet.
    pub ended: usize,
}

impl SessionCounts {
    /// The counts of `sessions` now.
    pub(super) fn of(sessions: &BTreeMap<TerminalSessionId, Arc<Session>>) -> Self {
        let running = sessions
            .values()
            .filter(|s| s.state() == SessionState::Running)
            .count();
        Self {
            running,
            ended: sessions.len() - running,
        }
    }
}

/// Sends `now` unless the watch already holds it. Called under the registry's lock, so two
/// recounts never send out of order.
pub(super) fn publish(counts: &watch::Sender<SessionCounts>, now: SessionCounts) {
    counts.send_if_modified(|held| {
        let changed = *held != now;
        *held = now;
        changed
    });
}

/// Recounts `held` once `session`'s program has exited, unless the registry is gone. Holds
/// neither, so a dropped registry's watch ends at once. Spawned on the caller's runtime.
pub(super) fn on_exit(
    session: &Session,
    held: Weak<Mutex<Held>>,
    counts: Weak<watch::Sender<SessionCounts>>,
) {
    let mut ended = session.shared().ended.subscribe();
    tokio::spawn(async move {
        // An error: the session's state is gone, so it was closed and the close recounted.
        if ended.wait_for(Option::is_some).await.is_err() {
            return;
        }
        if let (Some(held), Some(counts)) = (held.upgrade(), counts.upgrade()) {
            let held = held.lock().unwrap_or_else(|p| p.into_inner());
            publish(&counts, SessionCounts::of(&held.sessions));
        }
    });
}
