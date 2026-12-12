//! The server stops (a container stop, Ctrl-C, the desktop app closing the sidecar's stdin):
//! the turns in progress end where a restart would leave them, so the person can resume them.
//!
//! A turn the loop drives is told to let go at its next await, as a Stop does, but it is not
//! ended as stopped by the person: its provider request is dropped, nothing of the answer under
//! way is kept, and the turn stays saved `running`. [`Engine::recover`] then makes it what a
//! restart makes of it: a `turn-failed` card with reason `interrupted`, **Resume** and
//! **Stop**, the conversation needing the person. A turn waiting on a card is left as it is:
//! it survives a restart. Once the stop begins, no conversation is held again, so no action
//! starts and no turn is driven; a turn saved meanwhile but not driven is recovered the same way.
//!
//! The engine has no clock of its own to bound this: the server puts the time limit around
//! [`Engine::shutdown`].

use super::drive::Run;
use super::signal::Flag;
use super::{Engine, EngineError};
use crate::ids::ConversationId;
use crate::store::ChangeSet;
use std::sync::Arc;

/// The text of the `-32002` conflict an action gets once the server is stopping.
pub const STOPPING: &str = "Papote is stopping";

impl Engine {
    /// Begins the stop: from now on no conversation is held (an action is refused with
    /// [`STOPPING`], a turn is not driven), and every turn a loop drives is told to let go.
    /// Returns at once; `true` when this call began it. [`Engine::shutdown`] calls it first.
    pub fn begin_shutdown(&self) -> bool {
        // Raised under the holders' lock, which `try_hold` checks it under: none slips in.
        let map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        let first = self.closing.raise();
        for signals in map.values().filter_map(|held| held.signals.as_ref()) {
            // The interrupt first: the loop reads it once the stop wakes it.
            signals.interrupt.raise();
            signals.stop.raise();
        }
        first
    }

    /// Stops the engine for good: [`Engine::begin_shutdown`], then waits until every action
    /// and loop under way let go of its conversation, marks every turn left running
    /// interrupted ([`Engine::recover`]), and stops the plugins' processes
    /// ([`crate::plugin::PluginHost::shutdown`]). Returns how many turns were interrupted.
    ///
    /// Everything is saved when it returns: each change is one committed transaction. It may
    /// wait on a loop stuck in a wait the stop does not reach; the caller bounds it in time
    /// and can read what is still held from [`Engine::in_progress`].
    pub async fn shutdown(&self) -> Result<usize, EngineError> {
        let interrupted = self.release_turns().await;
        self.stop_plugins().await;
        interrupted
    }

    /// The first half of [`Engine::shutdown`]: [`Engine::begin_shutdown`], the wait for every
    /// holder to let go, and the turns left running marked interrupted. A caller that bounds
    /// this wait in time still calls [`Engine::stop_plugins`] when the bound runs out, so a
    /// stuck loop never leaves the plugins' processes running.
    pub async fn release_turns(&self) -> Result<usize, EngineError> {
        self.begin_shutdown();
        let holders: Vec<Arc<Flag>> = {
            let map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
            map.values().map(|held| held.released.clone()).collect()
        };
        for released in holders {
            released.wait().await;
        }
        self.recover().await
    }

    /// The second half of [`Engine::shutdown`]: stops the plugins' processes
    /// ([`crate::plugin::PluginHost::shutdown`]); none starts again.
    pub async fn stop_plugins(&self) {
        self.ports.plugins.shutdown().await;
    }

    /// The conversations an action or a loop still holds, for the log of a stop that ran out
    /// of time.
    pub fn in_progress(&self) -> Vec<ConversationId> {
        let map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        let mut ids: Vec<ConversationId> = map.keys().cloned().collect();
        ids.sort_by_key(ToString::to_string);
        ids
    }

    /// The loop's end when the server stops: saves the turn's counts (steps, cost) and the
    /// conversation as they are, the turn still `running`, for [`Engine::recover`].
    pub(super) async fn leave_interrupted(&self, run: &Run) -> Result<(), EngineError> {
        self.commit(ChangeSet {
            turns: vec![run.turn.clone()],
            conversations: vec![run.conv.clone()],
            ..Default::default()
        })
        .await
    }
}
