//! The registry of the activities running now ([`BackgroundRegistry`]): it gives each its id
//! and its slot, checks the caps and the texts, and publishes every change on the topic
//! `background` as `set ["slots", i]`.
//!
//! **Nobody leaves a spinner behind.** Each activity has an owner ([`BackgroundOwner`]), and
//! whoever watches that owner ends what it left: Papote's own code holds a
//! [`BackgroundGuard`], which ends its activity when dropped (an early return, a panic, a
//! task aborted); the server ends a connection's activities when it closes; the plugin host
//! ends a plugin process's when it stops, crashes or its component is started again.
//!
//! **Slots.** A new activity takes the first free slot, else one more at the end, so the
//! snapshot and every copy of it stay within [`MAX_TOTAL`] slots with the `set` op alone. A
//! change is published while the registry's lock is held, so the patches reach the sink in the
//! order the changes were made; the sink must not block, as [`EventSink`] says.

use super::{
    BackgroundActivity, BackgroundBegin, BackgroundError, BackgroundSnapshot, BackgroundUpdate,
    MAX_DETAIL, MAX_LABEL, MAX_TOTAL, clamp_progress, clean,
};
use crate::ids::{BackgroundId, IdGen, WorkspaceSlug};
use crate::path;
use crate::plugin::names::PluginId;
use crate::time::Clock;
use crate::view::{EventSink, PatchOp, Topic};
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, Weak};

/// Who an activity ends with, and who alone may change or end it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum BackgroundOwner {
    /// Papote's own code, which holds a [`BackgroundGuard`].
    Papote,
    /// A connection of the shell, by the server's number for it: its activities end when it
    /// closes.
    Client(u64),
    /// One process of a plugin's backend: its activities end when that process does. The
    /// generation tells it from the process started after it, whose activities stay.
    PluginProcess {
        /// The workspace the process runs for.
        workspace: WorkspaceSlug,
        /// The plugin.
        plugin: PluginId,
        /// The plugin host's count of the slot's starts.
        generation: u64,
    },
}

struct Entry {
    activity: BackgroundActivity,
    owner: BackgroundOwner,
    /// The name its owner gave it (a plugin's `id`), unique among that owner's.
    key: Option<String>,
}

struct Ports {
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    sink: Arc<dyn EventSink>,
}

/// The activities running now. One per server, shared by everything that declares one; code
/// not handed one uses a [`BackgroundRegistry::detached`] one.
pub struct BackgroundRegistry {
    /// `None`: the registry records nothing ([`BackgroundRegistry::detached`]).
    ports: Option<Ports>,
    /// In slot order, as the snapshot.
    slots: Mutex<Vec<Option<Entry>>>,
}

impl fmt::Debug for BackgroundRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BackgroundRegistry")
            .field("recording", &self.ports.is_some())
            .field("running", &self.lock().iter().flatten().count())
            .finish()
    }
}

impl BackgroundRegistry {
    /// A registry dating activities with `clock`, naming them with `ids` and publishing on
    /// `sink`.
    pub fn new(clock: Arc<dyn Clock>, ids: Arc<dyn IdGen>, sink: Arc<dyn EventSink>) -> Arc<Self> {
        Arc::new(Self {
            ports: Some(Ports { clock, ids, sink }),
            slots: Mutex::default(),
        })
    }

    /// A registry that records nothing: what code uses when the server handed it none (its
    /// tests, a tool built without a server). Every begin is refused, every guard is inert.
    pub fn detached() -> Arc<Self> {
        Arc::new(Self {
            ports: None,
            slots: Mutex::default(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Option<Entry>>> {
        // A panic while holding the lock leaves the slots usable.
        self.slots.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Begins an activity that ends with `owner`. Refused past the source's cap in its
    /// workspace or [`MAX_TOTAL`] in all, and without a label.
    pub fn begin(
        &self,
        owner: BackgroundOwner,
        begin: BackgroundBegin,
    ) -> Result<BackgroundId, BackgroundError> {
        self.insert(owner, None, begin)
    }

    /// As [`BackgroundRegistry::begin`], under the name `key` its owner chose: an activity of
    /// the same owner and key still running is ended first, so a key begun twice shows once.
    pub fn begin_keyed(
        &self,
        owner: BackgroundOwner,
        key: &str,
        begin: BackgroundBegin,
    ) -> Result<BackgroundId, BackgroundError> {
        self.insert(owner, Some(key.to_owned()), begin)
    }

    fn insert(
        &self,
        owner: BackgroundOwner,
        key: Option<String>,
        begin: BackgroundBegin,
    ) -> Result<BackgroundId, BackgroundError> {
        let ports = self.ports.as_ref().ok_or(BackgroundError::Detached)?;
        let label = clean(&begin.label, MAX_LABEL).ok_or(BackgroundError::NoLabel)?;
        if matches!(begin.source, super::BackgroundSource::Plugin { .. })
            && begin.workspace.is_none()
        {
            return Err(BackgroundError::NoWorkspace);
        }
        let mut slots = self.lock();
        let mut ops = Vec::new();
        if key.is_some() {
            ops = take(&mut slots, |e| e.owner == owner && e.key == key);
        }
        let outcome = place(ports, &mut slots, owner, key, label, begin);
        if let Ok((slot, activity)) = &outcome {
            ops.push(PatchOp::set(path!["slots", *slot], activity));
        }
        if !ops.is_empty() {
            ports.sink.publish(&Topic::Background, ops);
        }
        outcome.map(|(_, activity)| activity.id)
    }

    /// Changes the activity `id` of `owner`; one of another owner is not found.
    pub fn update(
        &self,
        owner: &BackgroundOwner,
        id: &BackgroundId,
        update: BackgroundUpdate,
    ) -> Result<(), BackgroundError> {
        self.change(|e| e.owner == *owner && e.activity.id == *id, update)
    }

    /// Changes the activity `owner` named `key`.
    pub fn update_keyed(
        &self,
        owner: &BackgroundOwner,
        key: &str,
        update: BackgroundUpdate,
    ) -> Result<(), BackgroundError> {
        self.change(
            |e| e.owner == *owner && e.key.as_deref() == Some(key),
            update,
        )
    }

    fn change(
        &self,
        pick: impl Fn(&Entry) -> bool,
        update: BackgroundUpdate,
    ) -> Result<(), BackgroundError> {
        let ports = self.ports.as_ref().ok_or(BackgroundError::NotFound)?;
        let label = match &update.label {
            Some(label) => Some(clean(label, MAX_LABEL).ok_or(BackgroundError::NoLabel)?),
            None => None,
        };
        let mut slots = self.lock();
        let (slot, entry) = slots
            .iter_mut()
            .enumerate()
            .find_map(|(i, e)| e.as_mut().filter(|e| pick(e)).map(|e| (i, e)))
            .ok_or(BackgroundError::NotFound)?;
        let before = entry.activity.clone();
        let activity = &mut entry.activity;
        if let Some(label) = label {
            activity.label = label;
        }
        if let Some(detail) = update.detail {
            activity.detail = detail.and_then(|d| clean(&d, MAX_DETAIL));
        }
        if let Some(estimate) = update.estimate {
            activity.expected_end_at = estimate.map(|e| e.end_at(ports.clock.now()));
        }
        if let Some(progress) = update.progress {
            activity.progress = progress.and_then(clamp_progress);
        }
        // An update that changes nothing (a progress told twice) is not published.
        if *activity != before {
            let op = PatchOp::set(path!["slots", slot], activity);
            ports.sink.publish(&Topic::Background, vec![op]);
        }
        Ok(())
    }

    /// Ends the activity `id` of `owner`. `false` when it is not running (ended already), or
    /// not this owner's.
    pub fn end(&self, owner: &BackgroundOwner, id: &BackgroundId) -> bool {
        self.remove(|e| e.owner == *owner && e.activity.id == *id) > 0
    }

    /// Ends the activity `owner` named `key`; `false` when none runs.
    pub fn end_keyed(&self, owner: &BackgroundOwner, key: &str) -> bool {
        self.remove(|e| e.owner == *owner && e.key.as_deref() == Some(key)) > 0
    }

    /// Ends every activity of `owner`, which is gone (a connection closed, a plugin's process
    /// stopped or crashed); answers how many.
    pub fn end_owner(&self, owner: &BackgroundOwner) -> usize {
        self.remove(|e| e.owner == *owner)
    }

    /// Ends every activity `plugin` declared in `workspace`, whoever owns it (its backend's
    /// processes, its views through the shell): the plugin was removed from the workspace.
    pub fn end_plugin(&self, workspace: &WorkspaceSlug, plugin: &PluginId) -> usize {
        self.remove(|e| {
            e.activity.workspace.as_ref() == Some(workspace)
                && matches!(&e.activity.source, super::BackgroundSource::Plugin { plugin: p } if p == plugin)
        })
    }

    fn remove(&self, pick: impl Fn(&Entry) -> bool) -> usize {
        let Some(ports) = &self.ports else {
            return 0;
        };
        let mut slots = self.lock();
        let ops = take(&mut slots, pick);
        let ended = ops.len();
        if ended > 0 {
            ports.sink.publish(&Topic::Background, ops);
        }
        ended
    }

    /// The activities running now, in slot order: the topic's snapshot.
    pub fn snapshot(&self) -> BackgroundSnapshot {
        let slots = self.lock();
        BackgroundSnapshot {
            slots: slots
                .iter()
                .map(|e| e.as_ref().map(|e| e.activity.clone()))
                .collect(),
        }
    }

    /// Begins an activity of Papote's own, ended when the guard is dropped. Never fails the
    /// work it describes: when it is refused (a cap, a detached registry) the guard is inert.
    pub fn scope(self: &Arc<Self>, begin: BackgroundBegin) -> BackgroundGuard {
        match self.begin(BackgroundOwner::Papote, begin) {
            Ok(id) => BackgroundGuard {
                registry: Arc::downgrade(self),
                id: Some(id),
            },
            Err(_) => BackgroundGuard::inert(),
        }
    }
}

/// Empties the slots `pick` keeps, answering the `set null` of each.
fn take(slots: &mut [Option<Entry>], pick: impl Fn(&Entry) -> bool) -> Vec<PatchOp> {
    let mut ops = Vec::new();
    for (i, slot) in slots.iter_mut().enumerate() {
        if slot.as_ref().is_some_and(&pick) {
            *slot = None;
            ops.push(PatchOp::set(path!["slots", i], &None::<BackgroundActivity>));
        }
    }
    ops
}

/// Puts a new activity in the first free slot, once the caps allow it.
fn place(
    ports: &Ports,
    slots: &mut Vec<Option<Entry>>,
    owner: BackgroundOwner,
    key: Option<String>,
    label: String,
    begin: BackgroundBegin,
) -> Result<(usize, BackgroundActivity), BackgroundError> {
    let running = || slots.iter().flatten();
    let cap = begin.source.cap();
    let same = running()
        .filter(|e| e.activity.source == begin.source && e.activity.workspace == begin.workspace)
        .count();
    if same >= cap {
        return Err(BackgroundError::TooMany(cap));
    }
    if running().count() >= MAX_TOTAL {
        return Err(BackgroundError::Full);
    }
    let now = ports.clock.now();
    let activity = BackgroundActivity {
        id: BackgroundId::generate(ports.ids.as_ref()),
        source: begin.source,
        workspace: begin.workspace,
        label,
        detail: begin.detail.and_then(|d| clean(&d, MAX_DETAIL)),
        started_at: now,
        expected_end_at: begin.estimate.map(|e| e.end_at(now)),
        progress: begin.progress.and_then(clamp_progress),
    };
    let entry = Some(Entry {
        activity: activity.clone(),
        owner,
        key,
    });
    let slot = match slots.iter().position(Option::is_none) {
        Some(free) => {
            slots[free] = entry;
            free
        }
        None => {
            slots.push(entry);
            slots.len() - 1
        }
    };
    Ok((slot, activity))
}

/// One of Papote's own activities, ended when this is dropped: kept by the code doing the
/// work, so a path that returns early, fails or panics leaves nothing in the tray.
#[must_use = "dropping the guard ends the activity at once"]
pub struct BackgroundGuard {
    registry: Weak<BackgroundRegistry>,
    id: Option<BackgroundId>,
}

impl BackgroundGuard {
    /// A guard of nothing: what a refused begin gives.
    pub fn inert() -> Self {
        Self {
            registry: Weak::new(),
            id: None,
        }
    }

    /// The activity's id; `None` for an inert guard.
    pub fn id(&self) -> Option<&BackgroundId> {
        self.id.as_ref()
    }

    /// Changes the activity while it runs; nothing for an inert guard.
    pub fn update(&self, update: BackgroundUpdate) {
        if let (Some(id), Some(registry)) = (&self.id, self.registry.upgrade()) {
            // Ended already or a label left empty: the work goes on either way.
            let _ = registry.update(&BackgroundOwner::Papote, id, update);
        }
    }

    /// Says what is being done now.
    pub fn set_label(&self, label: impl Into<String>) {
        self.update(BackgroundUpdate::default().with_label(label));
    }

    /// Says more about the step it is on.
    pub fn set_detail(&self, detail: impl Into<String>) {
        self.update(BackgroundUpdate::default().with_detail(Some(detail.into())));
    }

    /// Says how far it is, from 0 to 1.
    pub fn set_progress(&self, progress: f64) {
        self.update(BackgroundUpdate::default().with_progress(Some(progress)));
    }
}

impl fmt::Debug for BackgroundGuard {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("BackgroundGuard")
            .field("id", &self.id)
            .finish()
    }
}

impl Drop for BackgroundGuard {
    fn drop(&mut self) {
        if let (Some(id), Some(registry)) = (&self.id, self.registry.upgrade()) {
            registry.end(&BackgroundOwner::Papote, id);
        }
    }
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod tests;
