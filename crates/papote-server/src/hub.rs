//! Topics, their subscribers and their `seq`.
//!
//! The hub keeps the current value of each subscribed topic in memory, applies every patch
//! the core publishes to it, numbers the patch and sends it to the topic's subscribers. A
//! `sub` therefore always gets a snapshot consistent with the `seq` of the patches that follow,
//! including text that is still streaming and not yet saved. While a snapshot loads from the
//! store, patches are buffered and applied to it once it arrives. A patch a later buffered
//! `set` replaces is skipped: every `append` precedes the `set` that saves the whole message,
//! which the store may already hold. A conversation's answers still streaming exist only in
//! the engine's memory (the store saves them empty until they end): the server lays them over
//! the store's snapshot ([`Hub::loaded_with`]), and the buffered patches under them are dropped.
//!
//! A plugin's `view.event` reaches the same subscribers of `workspace/<slug>/plugins` as the
//! notification `plugin.event`, outside the patches: no `seq`, nothing kept.
//!
//! The bell's `notification`, `notifications.read`, `notifications.settled` and
//! `notifications.dismissed` reach **every** connection that said
//! `hello` ([`Hub::join`]), whatever topics it watches.

use crate::rpc::{PatchNotice, notification};
use papote_core::experimental::{EXPERIMENTAL_CHANGED, ExperimentalFlags};
use papote_core::notification::{
    NOTIFICATION, NOTIFICATIONS_DISMISSED, NOTIFICATIONS_READ, NOTIFICATIONS_SETTLED, Notification,
    NotificationsDismissed, NotificationsRead, NotificationsSettled,
};
use papote_core::plugin::auto_update::{PLUGIN_AUTO_UPDATED, PluginAutoUpdated};
use papote_core::plugin::event::{PLUGIN_EVENT, PluginEvent};
use papote_core::plugin::install_package::{PLUGIN_INSTALLED_CHANGED, PluginInstalledChanged};
use papote_core::plugin::links_changed::{LINK_CHANGED, LinksChanged};
use papote_core::plugin::reload::{PLUGIN_RELOADED, PluginReloaded};
use papote_core::plugin::sources_view::{PLUGIN_SOURCES_CHANGED, PluginSourcesChanged};
use papote_core::plugin::updates::{PLUGIN_UPDATES_CHANGED, PluginUpdatesChanged};
use papote_core::view::{EventSink, NOTICE, Notice, PatchOp, PathSeg, Topic, apply};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use tokio::sync::watch;

/// A connection's id within this process.
pub type ConnId = u64;

/// What goes out on a connection: JSON text, bounded.
pub use crate::outbox::Outbox;

#[derive(Default)]
struct TopicState {
    seq: u64,
    view: Option<Value>,
    /// Set while a `sub` loads the snapshot; dropped when it is in, which wakes the `sub`s
    /// that came meanwhile ([`Prepared::Wait`]).
    loader: Option<watch::Sender<()>>,
    /// The patches published while the snapshot loads, at most [`MAX_BUFFERED`].
    buffer: Vec<PatchOp>,
    /// More were published during this load than [`MAX_BUFFERED`]: the buffer was dropped,
    /// so the snapshot being loaded is stale and is not kept; the `sub` loads again.
    stale: bool,
    subscribers: HashMap<ConnId, Outbox>,
}

/// Most patches kept while a snapshot loads: past it the load is stale ([`TopicState::stale`])
/// rather than the buffer growing without bound under the hub's lock.
pub const MAX_BUFFERED: usize = 4096;

/// What a `sub` does next ([`Hub::sub_step`]).
pub enum SubStep {
    /// The snapshot was sent and the connection watches the topic.
    Attached,
    /// Load the snapshot, then call [`Hub::loaded`] and take the next step.
    Load,
    /// Another `sub` is loading it: wait until the receiver closes, then take the next step.
    Wait(watch::Receiver<()>),
}

/// Whether a snapshot must be loaded before attaching.
pub enum Prepared {
    /// The topic's value is in memory.
    Ready,
    /// Load it, then call [`Hub::loaded`].
    Load,
    /// Another `sub` is loading it: wait until the receiver closes, then prepare again, rather
    /// than read the store a second time.
    Wait(watch::Receiver<()>),
}

/// The topics of this process, and its connections for what reaches them all.
#[derive(Default)]
pub struct Hub {
    topics: Mutex<HashMap<Topic, TopicState>>,
    /// Every connection past `hello` ([`Hub::join`]).
    connections: Mutex<HashMap<ConnId, Outbox>>,
}

impl Hub {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<Topic, TopicState>> {
        // A panic while holding the lock leaves the map usable; views may be stale until the
        // next `sub`, which the `seq` check would request anyway.
        self.topics.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// First half of a `sub`: says whether the snapshot must be loaded, and if so starts
    /// buffering the topic's patches. Only one `sub` loads a topic at a time; the others wait
    /// for it.
    pub fn prepare(&self, topic: &Topic) -> Prepared {
        let mut topics = self.lock();
        let state = topics.entry(topic.clone()).or_default();
        if state.view.is_some() {
            Prepared::Ready
        } else {
            load_or_wait(state)
        }
    }

    /// One step of a `sub`, under one lock: attaches when the topic's value is in memory
    /// (sending, through `outbox` and before any later patch, the message `reply` builds from
    /// `(seq, snapshot)`), else says whether to load it or wait for the `sub` loading it. As
    /// the check and the attach are one, a last `unsub` elsewhere cannot drop the topic in
    /// between: the `sub` loads it again instead of failing.
    pub fn sub_step(
        &self,
        topic: &Topic,
        conn: ConnId,
        outbox: &Outbox,
        reply: impl FnOnce(u64, &Value) -> String,
    ) -> SubStep {
        let mut topics = self.lock();
        let state = topics.entry(topic.clone()).or_default();
        if let Some(view) = &state.view {
            // A closed outbox means the connection is gone; it is dropped on the next publish.
            let _ = outbox.send(reply(state.seq, view));
            state.subscribers.insert(conn, outbox.clone());
            return SubStep::Attached;
        }
        match load_or_wait(state) {
            Prepared::Wait(done) => SubStep::Wait(done),
            Prepared::Load | Prepared::Ready => SubStep::Load,
        }
    }

    /// The snapshot loaded after [`Prepared::Load`]: buffered patches are applied to it. `None`
    /// when loading failed.
    pub fn loaded(&self, topic: &Topic, snapshot: Option<Value>) {
        self.loaded_with(topic, snapshot, Vec::new());
    }

    /// As [`Hub::loaded`], with `newer`: values more recent than the store's, each at its
    /// path, with every patch published under that path so far already applied (the answers
    /// still streaming, `Engine::with_streaming`). They are laid over the snapshot, and the
    /// buffered patches under them are dropped, as the values hold them already. The caller
    /// must hold off any patch under those paths until this returns.
    pub fn loaded_with(
        &self,
        topic: &Topic,
        snapshot: Option<Value>,
        newer: Vec<(Vec<PathSeg>, Value)>,
    ) {
        let mut topics = self.lock();
        let Some(state) = topics.get_mut(topic) else {
            return;
        };
        if state.view.is_none()
            && !state.stale
            && let Some(mut view) = snapshot
        {
            let ok = lay_over(&mut view, newer, &state.buffer);
            state.view = ok.then_some(view);
        }
        // Wakes the `sub`s waiting on this load.
        state.loader = None;
        state.buffer = Vec::new();
        state.stale = false;
        if state.view.is_none() && state.subscribers.is_empty() {
            topics.remove(topic);
        }
    }

    /// Second half of a `sub`: registers the subscriber and sends it, through `outbox` and
    /// before any later patch, the message `reply` builds from `(seq, snapshot)`. Returns
    /// `false` if the topic has no value (its load failed).
    pub fn attach(
        &self,
        topic: &Topic,
        conn: ConnId,
        outbox: &Outbox,
        reply: impl FnOnce(u64, &Value) -> String,
    ) -> bool {
        let mut topics = self.lock();
        let Some(state) = topics.get_mut(topic) else {
            return false;
        };
        let Some(view) = &state.view else {
            return false;
        };
        // A closed outbox means the connection is gone; it is dropped on the next publish.
        let _ = outbox.send(reply(state.seq, view));
        state.subscribers.insert(conn, outbox.clone());
        true
    }

    /// The topics `pick` keeps that someone watches, with the value their subscribers hold:
    /// for a poller to compare a fresh read with it (`crate::agent_files`).
    pub fn watched_views(&self, pick: impl Fn(&Topic) -> bool) -> Vec<(Topic, Value)> {
        self.lock()
            .iter()
            .filter(|(topic, state)| !state.subscribers.is_empty() && pick(topic))
            .filter_map(|(topic, state)| Some((topic.clone(), state.view.clone()?)))
            .collect()
    }

    /// Removes a subscriber; forgets the topic's value when nobody watches it.
    pub fn detach(&self, topic: &Topic, conn: ConnId) {
        let mut topics = self.lock();
        if let Some(state) = topics.get_mut(topic) {
            state.subscribers.remove(&conn);
            if state.subscribers.is_empty() && state.loader.is_none() {
                topics.remove(topic);
            }
        }
    }

    /// A connection said `hello`: from now on it gets what reaches every connection (the
    /// bell). Joining again changes nothing.
    pub fn join(&self, conn: ConnId, outbox: &Outbox) {
        self.lock_connections().insert(conn, outbox.clone());
    }

    /// Removes a closed connection from every topic and from the connections.
    pub fn detach_all(&self, conn: ConnId) {
        self.lock_connections().remove(&conn);
        let mut topics = self.lock();
        topics.retain(|_, state| {
            state.subscribers.remove(&conn);
            !state.subscribers.is_empty() || state.loader.is_some()
        });
    }
}

impl Hub {
    fn lock_connections(&self) -> std::sync::MutexGuard<'_, HashMap<ConnId, Outbox>> {
        // As for the topics: a panic while holding it leaves the map usable.
        self.connections.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Sends `text` to every connection past `hello`; a closed one is dropped.
    fn tell_all(&self, text: String) {
        self.lock_connections()
            .retain(|_, outbox| outbox.send(text.clone()).is_ok());
    }

    /// Sends `plugin.reloaded` to every connection: a plugin's manifest, views and processes
    /// were read and started again (**Reload**); every window reloads its open views.
    pub fn plugin_reloaded(&self, reloaded: &PluginReloaded) {
        self.tell_all(notification(PLUGIN_RELOADED, reloaded));
    }

    /// Sends `plugin.installedChanged` to every connection: an installed plugin was installed,
    /// undone or removed; every window reads `plugin.installed` again.
    pub fn plugin_installed_changed(&self, changed: &PluginInstalledChanged) {
        self.tell_all(notification(PLUGIN_INSTALLED_CHANGED, changed));
    }

    /// Sends `plugin.sourcesChanged` to every connection: a saved source or the plugin update
    /// settings changed; every window reads `plugin.sources` again.
    pub fn plugin_sources_changed(&self) {
        self.tell_all(notification(
            PLUGIN_SOURCES_CHANGED,
            &PluginSourcesChanged {},
        ));
    }

    /// Sends `plugin.updatesChanged` to every connection: the update offers changed; every
    /// window reads `plugin.updates` again.
    pub fn plugin_updates_changed(&self, changed: &PluginUpdatesChanged) {
        self.tell_all(notification(PLUGIN_UPDATES_CHANGED, changed));
    }

    /// Sends `experimental.changed` to every connection: an experimental flag changed; its
    /// params are every flag after the change.
    pub fn experimental_changed(&self, flags: &ExperimentalFlags) {
        self.tell_all(notification(EXPERIMENTAL_CHANGED, flags));
    }

    /// Sends `general.changed` to every connection: a Papote-wide setting changed; its params
    /// are the whole view after the change.
    pub fn general_changed(&self, view: &papote_core::general::GeneralSettingsView) {
        self.tell_all(notification(papote_core::general::GENERAL_CHANGED, view));
    }

    /// Sends `plugin.autoUpdated` to every connection: the auto-update policy applied an update
    /// by itself (a bell entry says the same, with Undo).
    pub fn plugin_auto_updated(&self, updated: &PluginAutoUpdated) {
        self.tell_all(notification(PLUGIN_AUTO_UPDATED, updated));
    }

    /// Sends `text` to the connections watching `topic`, if any: an event, not a patch, so the
    /// topic's value and `seq` are untouched and with nobody watching it is lost.
    fn tell(&self, topic: &Topic, text: String) {
        let mut topics = self.lock();
        if let Some(state) = topics.get_mut(topic) {
            state
                .subscribers
                .retain(|_, outbox| outbox.send(text.clone()).is_ok());
        }
    }
}

impl EventSink for Hub {
    fn publish(&self, topic: &Topic, ops: Vec<PatchOp>) {
        let mut topics = self.lock();
        let Some(state) = topics.get_mut(topic) else {
            return; // Nobody watches it; the next `sub` loads it from the store.
        };
        let mut failed = false;
        match state.view.as_mut() {
            None if state.loader.is_some() => {
                if state.stale || state.buffer.len() + ops.len() > MAX_BUFFERED {
                    state.stale = true;
                    state.buffer = Vec::new();
                } else {
                    state.buffer.extend(ops.iter().cloned());
                }
            }
            None => {}
            Some(view) => {
                if ops.iter().any(|op| apply(view, op).is_err()) {
                    eprintln!("papote-server: patch did not apply to {topic}; next sub reloads it");
                    state.view = None;
                    failed = true;
                }
            }
        }
        if state.subscribers.is_empty() {
            return;
        }
        // A patch that did not apply here would leave each subscriber's copy as wrong as the
        // server's was: it goes out after a skipped `seq`, so every one sees a gap and
        // subscribes again.
        state.seq += if failed { 2 } else { 1 };
        let text = notification(
            "patch",
            &PatchNotice {
                topic: topic.to_string(),
                seq: state.seq,
                ops,
            },
        );
        state
            .subscribers
            .retain(|_, outbox| outbox.send(text.clone()).is_ok());
    }

    /// Sends `notice` to the connections watching `workspace/<slug>`: something for the person
    /// that belongs to no conversation (a plugin refused outside any turn). Not a patch: the
    /// topic's value and `seq` are untouched, and with nobody watching it is lost (Activity
    /// keeps the refusal).
    fn notice(&self, notice: Notice) {
        self.tell(
            &Topic::Workspace(notice.workspace.clone()),
            notification(NOTICE, &notice),
        );
    }

    /// Sends `turn.ended` to the connections watching `workspace/<slug>`: a turn of one of its
    /// conversations ended, for the views of the workspace. Not a patch; lost with nobody
    /// watching (the conversation's header and turns carry the end).
    fn turn_ended(&self, ended: papote_core::turn_ended::TurnEnded) {
        self.tell(
            &Topic::Workspace(ended.workspace.clone()),
            notification(papote_core::turn_ended::TURN_ENDED, &ended),
        );
    }

    /// Sends `notification` to every connection: a new entry of the bell, already saved.
    fn notification(&self, entry: Notification) {
        self.tell_all(notification(NOTIFICATION, &entry));
    }

    /// Sends `notifications.read` to every connection, so every window's bell follows.
    fn notifications_read(&self, read: NotificationsRead) {
        self.tell_all(notification(NOTIFICATIONS_READ, &read));
    }

    /// Sends `notifications.settled` to every connection: `needs-you` entries whose card the
    /// person answered (or a stop expired), so every window's bell shows the outcome.
    fn notifications_settled(&self, settled: NotificationsSettled) {
        self.tell_all(notification(NOTIFICATIONS_SETTLED, &settled));
    }

    /// Sends `notifications.dismissed` to every connection: entries the person removed for
    /// good, so every window's bell drops them.
    fn notifications_dismissed(&self, dismissed: NotificationsDismissed) {
        self.tell_all(notification(NOTIFICATIONS_DISMISSED, &dismissed));
    }

    /// Sends `plugin.event` to the connections watching the plugin's workspace
    /// (`workspace/<slug>/plugins`). Not a patch: the topic's value and `seq` are untouched,
    /// and with nobody watching the event is lost.
    fn plugin_event(&self, event: PluginEvent) {
        self.tell(
            &Topic::Plugins(event.workspace.clone()),
            notification(PLUGIN_EVENT, &event),
        );
    }

    /// Sends `link.changed` to the connections watching the plugin's workspace
    /// (`workspace/<slug>/plugins`), as `plugin.event` is: not a patch, lost with nobody
    /// watching (the shell then has nothing cached to drop).
    fn links_changed(&self, event: LinksChanged) {
        self.tell(
            &Topic::Plugins(event.workspace.clone()),
            notification(LINK_CHANGED, &event),
        );
    }
}

/// A load to start for a topic with no value, or the one under way to wait for.
fn load_or_wait(state: &mut TopicState) -> Prepared {
    if let Some(loader) = &state.loader {
        Prepared::Wait(loader.subscribe())
    } else {
        state.loader = Some(watch::channel(()).0);
        Prepared::Load
    }
}

/// Lays `newer` over a snapshot just read, then applies the patches buffered while it was
/// read, but for those under a path of `newer` (it holds them already) and those a later
/// buffered `set` replaces: the store may already hold what they did (a whole message saved
/// after its `append`s), and an `append` to text the snapshot lacks, or holds already, would
/// fail or double it. `false` when a patch that counts does not apply.
fn lay_over(view: &mut Value, newer: Vec<(Vec<PathSeg>, Value)>, buffer: &[PatchOp]) -> bool {
    let newer_paths: Vec<Vec<PathSeg>> = newer.iter().map(|(p, _)| p.clone()).collect();
    for (path, value) in newer {
        if apply(view, &PatchOp::Set { path, value }).is_err() {
            return false;
        }
    }
    // One pass from the end: the roots of the `set`s seen so far are those later than the op.
    let mut later_sets: HashSet<String> = HashSet::new();
    let mut superseded = vec![false; buffer.len()];
    for (i, op) in buffer.iter().enumerate().rev() {
        let path = path_of(op);
        superseded[i] = (0..=path.len()).any(|n| later_sets.contains(&key(&path[..n])));
        if let PatchOp::Set { path, .. } = op {
            later_sets.insert(key(path));
        }
    }
    buffer.iter().zip(superseded).all(|(op, superseded)| {
        let path = path_of(op);
        if superseded || newer_paths.iter().any(|root| path.starts_with(root)) {
            return true;
        }
        apply(view, op).is_ok()
    })
}

fn path_of(op: &PatchOp) -> &[PathSeg] {
    match op {
        PatchOp::Set { path, .. } | PatchOp::Append { path, .. } => path,
    }
}

/// A path as a key of a set: its segments as JSON, which tells a key from an index.
fn key(path: &[PathSeg]) -> String {
    serde_json::to_string(path).unwrap_or_default()
}

#[cfg(test)]
#[path = "hub_tests.rs"]
mod tests;
