//! The engine's event sink, watched for changes of a workspace's conversation list: each patch
//! the engine publishes at `["conversations", …]` of `workspace/<slug>` (a header saved, a
//! state, title, tag or cost changed, a conversation created or deleted) tells the plugin host,
//! which says `conversations.changed` to the views of the plugins granted `conversations.read`
//! there ([`papote_plugin_host::Host::conversations_changed`]).
//!
//! **Coalesced.** A turn saves its header at every step: the first change of a workspace starts
//! a window of [`COALESCE`], the changes during it are absorbed, and the host is told once at
//! its end, after which a change starts a new window. A view that lists on the event sees every
//! change made before it, so nothing is missed; at most one event a window reaches it.
//!
//! Every other call of the sink is passed on as it came.

use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::event::PluginEvent;
use papote_core::view::{EventSink, PatchOp, PathSeg, Topic};
use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// How long changes of one workspace's list are gathered before its plugins' views are told.
pub(crate) const COALESCE: Duration = Duration::from_secs(1);

/// What is told a workspace's list changed: the host, in the server.
pub(crate) type Tell = Arc<dyn Fn(&WorkspaceSlug) + Send + Sync>;

/// `inner`, watched (module doc).
pub(crate) struct Watched {
    inner: Arc<dyn EventSink>,
    tell: Tell,
    window: Duration,
    /// The workspaces whose window is open: told at its end.
    pending: Arc<Mutex<HashSet<WorkspaceSlug>>>,
}

/// The engine's sink `inner`, telling `host` of each workspace's list change, coalesced.
pub(crate) fn watched(
    inner: Arc<dyn EventSink>,
    host: papote_plugin_host::Host,
) -> Arc<dyn EventSink> {
    let tell: Tell = Arc::new(move |ws| host.conversations_changed(ws));
    Arc::new(Watched::new(inner, tell, COALESCE))
}

impl Watched {
    /// `inner`, telling `tell` at the end of each `window`.
    pub(crate) fn new(inner: Arc<dyn EventSink>, tell: Tell, window: Duration) -> Self {
        Self {
            inner,
            tell,
            window,
            pending: Arc::default(),
        }
    }

    /// Opens `ws`'s window unless it is open. Outside a Tokio runtime (no timer to wait on) the
    /// host is told at once.
    fn changed(&self, ws: &WorkspaceSlug) {
        let opened = self
            .pending
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(ws.clone());
        if !opened {
            return;
        }
        let (pending, tell, ws) = (self.pending.clone(), self.tell.clone(), ws.clone());
        // Closed before telling: a change made while the host is told opens a new window.
        let fire = move || {
            pending
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .remove(&ws);
            tell(&ws);
        };
        match tokio::runtime::Handle::try_current() {
            Ok(runtime) => {
                let window = self.window;
                runtime.spawn(async move {
                    tokio::time::sleep(window).await;
                    fire();
                });
            }
            Err(_) => fire(),
        }
    }
}

/// Whether `op` changes the conversation list of a workspace's snapshot.
fn touches_list(op: &PatchOp) -> bool {
    let (PatchOp::Set { path, .. } | PatchOp::Append { path, .. }) = op;
    matches!(path.first(), Some(PathSeg::Key(key)) if key == "conversations")
}

impl EventSink for Watched {
    fn publish(&self, topic: &Topic, ops: Vec<PatchOp>) {
        let changed = match topic {
            Topic::Workspace(ws) if ops.iter().any(touches_list) => Some(ws.clone()),
            _ => None,
        };
        self.inner.publish(topic, ops);
        if let Some(ws) = changed {
            self.changed(&ws);
        }
    }

    fn gone(&self, topic: &Topic) {
        self.inner.gone(topic);
    }

    fn plugin_event(&self, event: PluginEvent) {
        self.inner.plugin_event(event);
    }

    fn plugin_activity(&self, activity: papote_core::plugin::activity::Activity) {
        self.inner.plugin_activity(activity);
    }

    fn links_changed(&self, event: papote_core::plugin::links_changed::LinksChanged) {
        self.inner.links_changed(event);
    }

    fn notice(&self, notice: papote_core::view::Notice) {
        self.inner.notice(notice);
    }

    fn turn_ended(&self, ended: papote_core::turn_ended::TurnEnded) {
        self.inner.turn_ended(ended);
    }

    fn notification(&self, notification: papote_core::notification::Notification) {
        self.inner.notification(notification);
    }

    fn notifications_read(&self, read: papote_core::notification::NotificationsRead) {
        self.inner.notifications_read(read);
    }

    fn notifications_settled(&self, settled: papote_core::notification::NotificationsSettled) {
        self.inner.notifications_settled(settled);
    }

    fn notifications_dismissed(
        &self,
        dismissed: papote_core::notification::NotificationsDismissed,
    ) {
        self.inner.notifications_dismissed(dismissed);
    }
}

#[cfg(test)]
#[path = "plugin_conversations_watch_tests.rs"]
mod tests;
