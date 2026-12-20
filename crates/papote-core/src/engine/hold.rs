//! Who holds a conversation: one action at a time, a short one (a send, a card answer, a PAME
//! change) or the loop driving a turn, reachable by [`Engine::stop`] through its signals.

use super::signal::{Flag, Pulse, RunSignals};
use super::{Engine, EngineError};
use crate::ids::{ConversationId, RunId};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// A conversation's holder.
pub(super) struct Held {
    /// The signals of the turn the loop drives; `None` for a short action.
    pub signals: Option<Arc<RunSignals>>,
    /// Raised once the hold is released, for those that wait on a short action (and for
    /// [`Engine::shutdown`], which waits on every holder).
    pub released: Arc<Flag>,
}

pub(super) type Busy = HashMap<ConversationId, Held>;

/// Holds a conversation for one action; released on drop.
pub(super) struct Hold<'a> {
    busy: &'a Mutex<Busy>,
    id: ConversationId,
    pub signals: Option<Arc<RunSignals>>,
    released: Arc<Flag>,
    /// The engine's [`super::turn_watch::ReleaseHook`], called once the hold is let go.
    on_release: Option<&'a (dyn Fn() + Send + Sync)>,
    /// Bumped once the hold is let go, for the `papote.send_message` waits
    /// ([`super::send_message_wait`]).
    moved: &'a Pulse,
}

impl Drop for Hold<'_> {
    fn drop(&mut self) {
        {
            let mut map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
            map.remove(&self.id);
        }
        // Released first, so a `stop` or a loop woken here can take the conversation.
        if let Some(signals) = &self.signals {
            signals.ended.raise();
        }
        self.released.raise();
        self.moved.bump();
        if let Some(hook) = self.on_release {
            hook();
        }
    }
}

impl Engine {
    /// Holds the conversation for a short action, or [`EngineError::Busy`] at once when
    /// another action holds it; [`EngineError::Conflict`] once the server is stopping
    /// ([`Engine::shutdown`]), which takes no new action.
    pub(super) fn hold(&self, id: &ConversationId) -> Result<Hold<'_>, EngineError> {
        self.try_hold(id, None).map_err(|holder| match holder {
            Holder::Closing => EngineError::Conflict(super::shutdown::STOPPING.into()),
            _ => EngineError::Busy,
        })
    }

    /// Holds the conversation for the loop driving `run`, waiting while a short action holds
    /// it: those never wait on the person, and a turn saved `running` that no loop drives
    /// would stay `working` until a restart. [`EngineError::Busy`] when a loop drives a turn
    /// there.
    pub(super) async fn hold_for_run(
        &self,
        id: &ConversationId,
        run: &RunId,
    ) -> Result<Hold<'_>, EngineError> {
        let signals = Arc::new(RunSignals::new(run.clone()));
        self.hold_when_free(id, Some(signals))
            .await
            .map_err(|_| EngineError::Busy)
    }

    /// Holds the conversation, waiting while a short action holds it. `Err` with the signals
    /// of the loop that drives a turn there; `Err(None)` once the server is stopping.
    pub(super) async fn hold_when_free(
        &self,
        id: &ConversationId,
        signals: Option<Arc<RunSignals>>,
    ) -> Result<Hold<'_>, Option<Arc<RunSignals>>> {
        loop {
            match self.try_hold(id, signals.clone()) {
                Ok(hold) => return Ok(hold),
                Err(Holder::Loop(running)) => return Err(Some(running)),
                Err(Holder::Short(released)) => released.wait().await,
                Err(Holder::Closing) => return Err(None),
            }
        }
    }

    /// The signals of the loop driving a turn in the conversation, if one does;
    /// [`EngineError::Busy`] while a short action holds it.
    pub(super) fn driving(
        &self,
        id: &ConversationId,
    ) -> Result<Option<Arc<RunSignals>>, EngineError> {
        let map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        match map.get(id).map(|held| &held.signals) {
            Some(Some(signals)) => Ok(Some(signals.clone())),
            Some(None) => Err(EngineError::Busy),
            None => Ok(None),
        }
    }

    fn try_hold(
        &self,
        id: &ConversationId,
        signals: Option<Arc<RunSignals>>,
    ) -> Result<Hold<'_>, Holder> {
        let mut map = self.busy.lock().unwrap_or_else(|p| p.into_inner());
        // Checked under the map's lock, as [`Engine::begin_shutdown`] raises it: no hold is
        // taken after it collected the holders to wait for.
        if self.closing.is_raised() {
            return Err(Holder::Closing);
        }
        if let Some(held) = map.get(id) {
            return Err(match &held.signals {
                Some(running) => Holder::Loop(running.clone()),
                None => Holder::Short(held.released.clone()),
            });
        }
        let released = Arc::new(Flag::default());
        map.insert(
            id.clone(),
            Held {
                signals: signals.clone(),
                released: released.clone(),
            },
        );
        Ok(Hold {
            busy: &self.busy,
            id: id.clone(),
            signals,
            released,
            on_release: self.on_release.as_deref(),
            moved: &self.waits.moved,
        })
    }
}

/// Who holds a conversation another action wanted.
enum Holder {
    /// A short action: wait on its release.
    Short(Arc<Flag>),
    /// The loop driving a turn.
    Loop(Arc<RunSignals>),
    /// None: the server is stopping.
    Closing,
}
