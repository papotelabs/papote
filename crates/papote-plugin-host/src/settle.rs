//! A workspace's tool list and the starts it depends on: what a step is offered
//! ([`PluginHost::tools`](papote_core::plugin::PluginHost::tools)), which plugins have a start
//! under way or due ([`PluginHost::unsettled`](papote_core::plugin::PluginHost::unsettled)), and
//! the wait for them
//! ([`PluginHost::settle_starts`](papote_core::plugin::PluginHost::settle_starts)).
//!
//! A step's list never waits for a plugin something else is starting, and gives the ones it
//! starts one start timeout, their component's compile included: a plugin that takes longer is
//! offered on a later step. An outside agent has no later step to be offered it on, its list
//! being fixed for a whole segment. So after a call of its own that may have changed its tools
//! (a plugin just added compiles its component; one read again from its folder starts in a task
//! of its own) the engine waits here for the starts that call caused, then reads the list.

use crate::host::{Host, Slot, lock};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::view::PluginState;
use papote_core::provider::ToolSpec;
use std::collections::BTreeSet;
use std::sync::Arc;

impl Host {
    /// [`PluginHost::tools`](papote_core::plugin::PluginHost::tools): idle plugins are started
    /// in parallel, each in its own task. Those whose tool list is unknown are waited for, all
    /// under one start timeout; those with a known list (from a start before a restart) are
    /// offered it at once. A plugin already starting is not waited for; a failed one offers
    /// nothing.
    pub(crate) async fn step_tools(&self, ws: &WorkspaceSlug) -> Vec<ToolSpec> {
        let slots = self.backends(ws);
        let mut starts = Vec::new();
        for slot in &slots {
            let (phase, known) = {
                let st = lock(&slot.state);
                (st.phase, st.tools.is_some())
            };
            // A plugin stopped idle offers the list it gave and starts on its next call; one
            // never started is started now.
            let start = match phase {
                PluginState::Idle => true,
                PluginState::StoppedIdle => !known,
                _ => false,
            };
            if start {
                let start = self.inner.start_in_background(slot.clone());
                if !known {
                    starts.push(start);
                }
            }
        }
        if !starts.is_empty() {
            let all = async {
                for start in starts {
                    // A start that failed shows on the topic.
                    let _ = start.await;
                }
            };
            // Past the timeout the starts go on in their tasks: offered on a later step.
            let _ = tokio::time::timeout(self.inner.timeouts.start, all).await;
        }
        slots
            .iter()
            .filter_map(|slot| {
                let st = lock(&slot.state);
                match st.phase {
                    PluginState::Failed | PluginState::NoBackend => None,
                    _ => st.tools.clone(),
                }
            })
            .flatten()
            .collect()
    }

    /// The slots of `ws` whose start is under way (its component's compile included) or due:
    /// [`Host::step_tools`] starts every idle one, and one stopped idle that never listed its
    /// tools. A running, failed or stopped plugin with a list is settled: what it offers
    /// changes only when something starts it again.
    fn unsettled_slots(&self, ws: &WorkspaceSlug) -> Vec<Arc<Slot>> {
        let unsettled = |slot: &Arc<Slot>| {
            let st = lock(&slot.state);
            match st.phase {
                PluginState::Starting | PluginState::Idle => true,
                PluginState::StoppedIdle => st.tools.is_none(),
                _ => false,
            }
        };
        self.backends(ws).into_iter().filter(unsettled).collect()
    }

    /// [`PluginHost::unsettled`](papote_core::plugin::PluginHost::unsettled): the ids of
    /// [`Host::unsettled_slots`].
    pub(crate) fn unsettled_in(&self, ws: &WorkspaceSlug) -> BTreeSet<String> {
        let slots = self.unsettled_slots(ws);
        slots.iter().map(|s| s.manifest.id.to_string()).collect()
    }

    /// [`PluginHost::settle_starts`](papote_core::plugin::PluginHost::settle_starts): joins the
    /// start of each unsettled plugin of `ws` but those of `except`. A start is one at a time
    /// per slot, so starting a plugin again waits for the start under way, and that start waits
    /// for its component's compile.
    ///
    /// No timeout of its own: a compile is stopped at its limit and a start at the start
    /// timeout, and one that fails ends as one that succeeds (it shows on the topic). The
    /// starts run in tasks of their own, so dropping this future (the person stopped the turn)
    /// ends the wait and leaves no start half done.
    pub(crate) async fn starts_settled(&self, ws: &WorkspaceSlug, except: &BTreeSet<String>) {
        let starts: Vec<_> = self
            .unsettled_slots(ws)
            .into_iter()
            .filter(|slot| !except.contains(slot.manifest.id.as_str()))
            .map(|slot| self.inner.start_in_background(slot))
            .collect();
        for start in starts {
            let _ = start.await;
        }
    }
}

#[cfg(test)]
#[path = "settle_tests.rs"]
mod tests;
