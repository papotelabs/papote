//! The plugins' background activities ([`papote_core::background`]): what a backend's
//! `background.*` notifications declare, and the host's own (a component being compiled, a
//! plugin being started), all in the registry the server bound ([`Host::set_background`]).
//!
//! - **Whose.** The source and the workspace are the slot's, never the plugin's word; the
//!   owner is the slot's process of this start ([`BackgroundOwner::PluginProcess`]).
//! - **No permission.** An activity only displays. A plugin is bounded by the registry's cap
//!   and text limits, and its begins and updates by a rate of their own ([`Push::Background`]):
//!   the excess is dropped and logged once per burst. An end is never dropped.
//! - **No spinner left.** [`EndWithProcess`] ends a process's activities when the task that
//!   reads it ends: it exited, crashed, was stopped idle, reloaded or removed. A runner that
//!   starts its component again says so itself (`background.reset`).

use crate::host::{Host, Inner, Slot, lock, read};
use crate::push_rate::{PER_SECOND, Push, Verdict};
use papote_core::background::plugin::PluginBackground;
use papote_core::background::{
    BackgroundBegin, BackgroundError, BackgroundGuard, BackgroundOwner, BackgroundRegistry,
    PapotePart,
};
use serde_json::Value;
use std::sync::{Arc, Weak};
use std::time::Instant;

impl Host {
    /// Binds where the plugins' background activities, and the host's own, are shown: the
    /// server's registry. Until then nothing is recorded.
    pub fn set_background(&self, registry: Arc<BackgroundRegistry>) {
        *self
            .inner
            .background
            .write()
            .unwrap_or_else(|p| p.into_inner()) = registry;
    }
}

impl Inner {
    /// The registry now ([`Host::set_background`]).
    pub(crate) fn background(&self) -> Arc<BackgroundRegistry> {
        read(&self.background).clone()
    }

    /// Shows `slot`'s plugin as starting in its workspace, until the guard is dropped.
    pub(crate) fn starting(&self, slot: &Slot) -> BackgroundGuard {
        let label = format!("Starting the {} plugin", slot.manifest.name);
        let begin = BackgroundBegin::papote(PapotePart::PluginHost, label)
            .in_workspace(Some(slot.ws.clone()));
        self.background().scope(begin)
    }

    /// What shows the component of plugin `id` as being compiled. One compile serves every
    /// workspace, so it is tied to none.
    pub(crate) fn compiling(&self, id: &str) -> BackgroundBegin {
        let name = self
            .entry(id)
            .and_then(|e| e.manifest.as_ref().ok().map(|m| m.name.clone()))
            .unwrap_or_else(|| id.to_owned());
        BackgroundBegin::papote(
            PapotePart::PluginHost,
            format!("Compiling the {name} plugin"),
        )
    }
}

/// The owner of what the process of `slot` started as `generation` declares.
fn process(slot: &Slot, generation: u64) -> BackgroundOwner {
    BackgroundOwner::PluginProcess {
        workspace: slot.ws.clone(),
        plugin: slot.manifest.id.clone(),
        generation,
    }
}

/// A `background.*` notification from the process of `slot` started as `generation`.
pub(crate) fn on_notification(
    host: &Inner,
    slot: &Slot,
    generation: u64,
    method: &str,
    params: Value,
) {
    let message = match PluginBackground::from_plugin(&slot.ws, &slot.manifest.id, method, params) {
        Some(Ok(message)) => message,
        Some(Err(e)) => return crate::status::log(slot, format_args!("{method} dropped: {e}")),
        None => return crate::status::log(slot, format_args!("{method} dropped: not known")),
    };
    if message.adds() {
        let verdict = lock(&slot.state)
            .pushes
            .take(Push::Background, Instant::now());
        if let Verdict::Drop { first } = verdict {
            if first {
                crate::status::log(
                    slot,
                    format_args!("{method}: over {PER_SECOND} a second, the excess is dropped"),
                );
            }
            return;
        }
    }
    match message.apply(&host.background(), &process(slot, generation)) {
        // An update or an end of a name not running (ended already, its begin refused or
        // dropped) is nothing to tell; nor is a host bound to no registry.
        Ok(()) | Err(BackgroundError::NotFound | BackgroundError::Detached) => {}
        Err(e) => crate::status::log(slot, format_args!("{method} dropped: {e}")),
    }
}

/// Ends the activities of one process of a slot when dropped: held by the task that reads the
/// process, so they end however that task does.
pub(crate) struct EndWithProcess {
    host: Weak<Inner>,
    owner: BackgroundOwner,
}

impl EndWithProcess {
    /// For the process of `slot` started as `generation`.
    pub(crate) fn of(host: &Weak<Inner>, slot: &Slot, generation: u64) -> Self {
        Self {
            host: host.clone(),
            owner: process(slot, generation),
        }
    }
}

impl Drop for EndWithProcess {
    fn drop(&mut self) {
        // A host that is gone took its registry's publisher with it: nothing left to tell.
        if let Some(host) = self.host.upgrade() {
            host.background().end_owner(&self.owner);
        }
    }
}
