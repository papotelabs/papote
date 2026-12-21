//! What the engine is given before the [`App`] that holds it exists, bound once it does
//! ([`LateApp::bind`]): the plugin sources of `papote.add_plugin_source`
//! ([`LateFolderSources`]), Papote's own settings of the two global settings tools
//! ([`LateGlobalSettings`]) and the starter of the turns `papote.send_message` starts in other
//! conversations ([`LateTurnStarter`]), which is also the timer that purges each deletion once
//! its undo window is over. All hold the app weakly, so the two never keep each other alive.

use crate::folder_sources::LateFolderSources;
use crate::global_settings::LateGlobalSettings;
use crate::methods::App;
use papote_core::engine::{Engine, PurgeTimer};
use papote_core::ids::RunId;
use papote_core::send_message::TurnStarter;
use papote_core::time::{Sleep, Timer};
use std::sync::{Arc, OnceLock, Weak};
use std::time::Duration;

/// The engine's [`TurnStarter`] over the [`App`]: a turn the engine saved in a conversation no
/// request is waiting on is driven in a task of its own, as a turn the person's message starts
/// is ([`App::spawn_turn`]).
#[derive(Default)]
pub(crate) struct LateTurnStarter(OnceLock<Weak<App>>);

impl TurnStarter for LateTurnStarter {
    /// Before [`LateApp::bind`], or once the app is gone, the turn is not driven: it stays
    /// saved `running`, and the next start recovers it as it does a turn a stop cut.
    fn start(&self, turn: RunId) {
        match self.0.get().and_then(Weak::upgrade) {
            Some(app) => app.spawn_turn(turn),
            None => eprintln!(
                "papote-server: turn {turn} was started while the server was not serving: not \
                 driven"
            ),
        }
    }

    /// The timeout of `papote.wait_conversation`.
    fn sleep(&self, ms: u64) -> Option<papote_core::send_message::Sleep> {
        Some(Box::pin(tokio::time::sleep(Duration::from_millis(ms))))
    }
}

/// The engine's [`Timer`] on the server's runtime, Tokio's clock as above: what bounds a
/// `papote.send_message` that waits for its answer.
impl Timer for LateTurnStarter {
    fn sleep(&self, duration: Duration) -> Sleep {
        Box::pin(tokio::time::sleep(duration))
    }
}

/// The engine's [`PurgeTimer`] over the [`App`]: every deletion, the person's
/// (`conversation.delete`, `conversation.reject`) or an agent's (`papote.delete_conversation`),
/// is purged once its undo window is over ([`App::schedule_purge`]).
impl PurgeTimer for LateTurnStarter {
    /// Before [`LateApp::bind`], or once the app is gone, nothing is scheduled: the deletion
    /// stays hidden and the next start purges it.
    fn deleted(&self, undo_ms: i64) {
        if let Some(app) = self.0.get().and_then(Weak::upgrade) {
            app.schedule_purge(undo_ms);
        }
    }
}

/// The late bindings of one server.
#[derive(Default)]
pub(crate) struct LateApp {
    /// For [`papote_core::engine::Engine::with_folder_sources`].
    pub(crate) folders: Arc<LateFolderSources>,
    /// For [`papote_core::engine::Engine::with_global_settings`]: Papote's own settings are
    /// changed by the two tools as by `experimental.set`, `providers.set*` and `general.set`.
    pub(crate) settings: Arc<LateGlobalSettings>,
    /// For [`papote_core::engine::Engine::with_turn_starter`] and, as the clock a
    /// `papote.send_message` wait is bounded by, [`papote_core::engine::Engine::with_timer`];
    /// and for [`papote_core::engine::Engine::with_purge_timer`].
    pub(crate) turns: Arc<LateTurnStarter>,
}

impl LateApp {
    /// `engine` over all of them, before the app they are bound to exists.
    pub(crate) fn attach(&self, engine: Engine) -> Engine {
        engine
            .with_folder_sources(self.folders.clone())
            .with_global_settings(self.settings.clone())
            .with_turn_starter(self.turns.clone())
            .with_timer(self.turns.clone())
            .with_purge_timer(self.turns.clone())
    }

    /// Binds `app` to all three; a second call changes nothing.
    pub(crate) fn bind(&self, app: &Arc<App>) {
        self.folders.bind(app);
        self.settings.bind(app);
        let _ = self.turns.0.set(Arc::downgrade(app));
    }
}
