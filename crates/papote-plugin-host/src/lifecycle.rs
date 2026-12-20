//! A plugin process's life after its start: its notifications and its exit, a reset (Reload,
//! a folder change), and the **idle stop** (wiki: Plugin runtime › Process lifecycle).
//!
//! **The idle rule.** A plugin's process is idle while nothing below is under way:
//! - a call to it: a tool call, a handler call (a view's `call`, a command, a menu item, a
//!   search, a link), a status refresh, or a `slot.call` contributor call (counted from
//!   before its process is started, so a stop never cuts a call that is starting it);
//! - an open view of it in the shell (`plugin.viewOpened` until `plugin.viewClosed`, or until
//!   the connection that opened it ends);
//! - a program its runner started and that has not ended (the runner's `activity` reports,
//!   `started` then its end).
//!
//! Its idle time counts from when the last of these ended, or from its start. Once it reaches
//! the workspace's delay ([`PluginHost::set_idle_stop`], `pluginIdleMinutes`, 10 minutes unless
//! set; never when 0), the process is stopped and the plugin shows
//! [`PluginState::StoppedIdle`]: not a failure, its credential withdrawn as at any stop, its
//! tool list kept and still offered to the model, its status values kept. Its next call starts
//! it again ([`PluginState::startable`]); a step's tool list does not. A plugin whose manifest
//! says `backend.keepAlive: true` is never stopped so (nor, with a runner, its programs). Push
//! notifications from the plugin (`status.changed`, `view.event`) are not use: a plugin that
//! pushes to an open view is kept up by the view.
//!
//! [`PluginHost::set_idle_stop`]: papote_core::plugin::PluginHost::set_idle_stop

use crate::client::Event;
use crate::host::{Inner, Slot, lock};
use papote_core::background::plugin::BACKGROUND_PREFIX;
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{
    Activity, ActivityInterface, ActivityOutcome, PROCESS_STARTED,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::view::PluginState;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};
use tokio::sync::{Notify, mpsc};

/// The idle delay of a workspace the core never told: the setting's default.
pub(crate) const DEFAULT_IDLE: Duration = Duration::from_secs(10 * 60);

/// The longest the watcher sleeps before it looks again (a use that ended is seen then).
const LONGEST_NAP: Duration = Duration::from_secs(30);

/// Each workspace's idle delay, as the core last said; `None`: never stop.
#[derive(Default)]
pub(crate) struct IdleStops {
    delays: Mutex<HashMap<WorkspaceSlug, Option<Duration>>>,
    /// Wakes the watchers when a delay changes, so a new one applies at once.
    changed: Arc<Notify>,
}

impl IdleStops {
    /// The delay of `ws`: as set, else [`DEFAULT_IDLE`].
    pub(crate) fn of(&self, ws: &WorkspaceSlug) -> Option<Duration> {
        lock(&self.delays)
            .get(ws)
            .copied()
            .unwrap_or(Some(DEFAULT_IDLE))
    }

    /// Sets the delay of `ws` and wakes the watchers to read it.
    pub(crate) fn set(&self, ws: &WorkspaceSlug, after: Option<Duration>) {
        lock(&self.delays).insert(ws.clone(), after);
        self.changed.notify_waiters();
    }
}

/// What keeps a slot's process from its idle stop. Kept in the slot's state, under its lock.
#[derive(Debug, Default)]
pub(crate) struct Busy {
    /// Calls under way.
    calls: u32,
    /// Views open in the shell.
    views: u32,
    /// Programs its runner started that have not ended; reset at each start.
    programs: u32,
    /// When the last use ended, or the process started.
    since: Option<Instant>,
}

impl Busy {
    /// How long it has been idle; `None` while in use.
    fn idle_for(&self) -> Option<Duration> {
        if self.calls + self.views + self.programs > 0 {
            return None;
        }
        Some(self.since.map_or(Duration::ZERO, |t| t.elapsed()))
    }

    /// A process started: idle from now, no program of it running.
    pub(crate) fn started(&mut self) {
        self.programs = 0;
        self.since = Some(Instant::now());
    }

    fn ended(&mut self) {
        self.since = Some(Instant::now());
    }

    /// The views open in the shell.
    pub(crate) fn views(&self) -> u32 {
        self.views
    }

    /// Counts `n` views more: those of a slot this one replaces (a **Reload**).
    pub(crate) fn add_views(&mut self, n: u32) {
        self.views += n;
    }

    /// Counts a program of the runner started or ended, from its `activity` report. Only an
    /// allowed `process` report counts: a refused run or a failed start (a program missing, a
    /// spawn that failed) never started, and is reported once, with no end to match.
    fn count_program(&mut self, activity: &Activity) {
        if activity.interface != ActivityInterface::Process
            || activity.outcome != ActivityOutcome::Allowed
        {
            return;
        }
        if activity.reason.as_deref() == Some(PROCESS_STARTED) {
            self.programs += 1;
        } else {
            self.programs = self.programs.saturating_sub(1);
            self.ended();
        }
    }
}

/// A call to a slot's plugin under way: not idle until it is dropped.
pub(crate) struct InUse(Arc<Slot>);

impl InUse {
    /// Counts a call to `slot` from now; take it before starting the process.
    pub(crate) fn of(slot: &Arc<Slot>) -> Self {
        lock(&slot.state).busy.calls += 1;
        Self(slot.clone())
    }
}

impl Drop for InUse {
    fn drop(&mut self) {
        let mut st = lock(&self.0.state);
        st.busy.calls = st.busy.calls.saturating_sub(1);
        st.busy.ended();
    }
}

impl Inner {
    /// A view of `plugin` opened in `ws` (nothing for a plugin not added there).
    pub(crate) fn view_opened(&self, ws: &WorkspaceSlug, plugin: &str) {
        if let Ok(slot) = self.slot(ws, plugin) {
            lock(&slot.state).busy.views += 1;
        }
    }

    /// A view of `plugin` in `ws` closed; its idle time starts now when it was the last use.
    /// The person's take-overs of the plugin's terminals end with its last view.
    pub(crate) fn view_closed(&self, ws: &WorkspaceSlug, plugin: &str) {
        let Some(slot) = self.existing(ws, plugin) else {
            return;
        };
        let last = {
            let mut st = lock(&slot.state);
            st.busy.views = st.busy.views.saturating_sub(1);
            st.busy.ended();
            st.busy.views == 0
        };
        let terminals = self
            .sandbox
            .as_ref()
            .and_then(|s| s.terminal.terminals.as_ref());
        if let (true, Some(terminals), Ok(plugin)) = (last, terminals, PluginId::parse(plugin)) {
            terminals.release_holds(ws, &plugin);
        }
    }

    /// Stops `slot`'s process of `generation` if it is still idle for `after`: under the start
    /// lock, so no start runs meanwhile and the state published is the last word.
    async fn stop_idle(&self, slot: &Slot, generation: u64, after: Duration) {
        let _starting = slot.start.lock().await;
        let old = {
            let mut st = lock(&slot.state);
            let idle = st.busy.idle_for().is_some_and(|d| d >= after);
            if st.generation != generation || st.client.is_none() || !idle {
                return;
            }
            st.generation += 1;
            st.client.take()
        };
        if let Some(client) = old {
            client.kill();
        }
        self.withdraw_credential(slot);
        eprintln!(
            "papote-server: plugin {} in {}: stopped after {} idle",
            slot.manifest.id,
            slot.ws,
            spoken(after)
        );
        self.set_phase(slot, PluginState::StoppedIdle, None);
    }
}

/// Counts a program of `slot`'s runner started or ended, from its `activity` report.
pub(crate) fn count_program(slot: &Slot, activity: &Activity) {
    lock(&slot.state).busy.count_program(activity);
}

/// Watches the process of `generation` of `slot` until it ends, and stops it once idle for its
/// workspace's delay. Never for a `keepAlive` backend.
pub(crate) async fn watch_idle(host: Weak<Inner>, slot: Arc<Slot>, generation: u64) {
    if slot.manifest.backend.as_ref().is_some_and(|b| b.keep_alive) {
        return;
    }
    loop {
        let Some(changed) = host.upgrade().map(|h| h.idle.changed.clone()) else {
            return;
        };
        // Listening before the delay is read, so a change made meanwhile is not missed.
        let mut woken = std::pin::pin!(changed.notified());
        woken.as_mut().enable();
        let nap = {
            let Some(host) = host.upgrade() else { return };
            let after = host.idle.of(&slot.ws);
            let idle = {
                let st = lock(&slot.state);
                if st.generation != generation || st.client.is_none() {
                    return;
                }
                st.busy.idle_for()
            };
            match (after, idle) {
                (Some(after), Some(idle)) if idle >= after => {
                    host.stop_idle(&slot, generation, after).await;
                    // Still in use after all (a call began meanwhile): look again later.
                    after.min(LONGEST_NAP)
                }
                (Some(after), Some(idle)) => (after - idle).min(LONGEST_NAP),
                (Some(after), None) => after.min(LONGEST_NAP),
                (None, _) => LONGEST_NAP,
            }
        };
        // Woken early by a changed delay; either way, look again.
        let _ = tokio::time::timeout(nap, woken).await;
    }
}

/// A delay as said to the person or in the log: whole minutes from one minute up, whole seconds
/// from one second, else milliseconds.
pub(crate) fn spoken(d: Duration) -> String {
    match d.as_secs() {
        s if s >= 60 => format!("{} minutes", s / 60),
        0 => format!("{} ms", d.as_millis()),
        s => format!("{s} seconds"),
    }
}

/// Handles one process's notifications and its exit.
pub(crate) async fn events(
    host: Weak<Inner>,
    slot: Arc<Slot>,
    generation: u64,
    mut rx: mpsc::UnboundedReceiver<Event>,
    copy: Option<Arc<crate::devcopy::DevCopy>>,
) {
    // Held until the process's output ends: its dev copy is removed after it.
    let _copy = copy;
    // What it declared in the tray ends with it, however this task ends.
    let _activities = crate::background::EndWithProcess::of(&host, &slot, generation);
    while let Some(event) = rx.recv().await {
        let Some(host) = host.upgrade() else { return };
        match event {
            Event::Notification { method, params } if method.starts_with(BACKGROUND_PREFIX) => {
                crate::background::on_notification(&host, &slot, generation, &method, params);
            }
            Event::Notification { method, params } => {
                crate::status::on_notification(&host, &slot, &method, params);
            }
            Event::Exited(why) => {
                let current = {
                    let mut st = lock(&slot.state);
                    let current = st.generation == generation;
                    if current {
                        st.client = None;
                        // Under the state lock: a new start raises the generation under it
                        // before it issues its credential, so this never withdraws that one.
                        host.withdraw_credential(&slot);
                    }
                    current
                };
                if current {
                    eprintln!("papote-server: plugin {} failed: {why}", slot.manifest.id);
                    host.set_phase(&slot, PluginState::Failed, Some(why));
                }
            }
        }
    }
}

/// Resets a slot to idle, killing its process: the next call starts it again. Its tool list
/// is kept, so steps offer it while the plugin starts again.
pub(crate) async fn reset(host: &Inner, slot: &Slot) {
    let _starting = slot.start.lock().await;
    let old = {
        let mut st = lock(&slot.state);
        st.generation += 1;
        st.client.take()
    };
    if let Some(client) = old {
        client.kill();
    }
    host.withdraw_credential(slot);
    host.set_phase(slot, PluginState::Idle, None);
}

#[cfg(test)]
mod tests {
    use super::*;
    use papote_core::plugin::missing_program::PROGRAM_MISSING;
    use papote_core::plugin::names::PluginId;

    fn report(outcome: ActivityOutcome, reason: &str) -> Activity {
        Activity::one(
            WorkspaceSlug::parse("dev").unwrap_or_else(|e| panic!("{e}")),
            PluginId::parse("files").unwrap_or_else(|e| panic!("{e}")),
            ActivityInterface::Process,
            "rg".into(),
            outcome,
            0,
            Some(reason.into()),
        )
    }

    #[test]
    fn a_program_that_failed_to_start_does_not_keep_the_plugin_up() {
        let mut busy = Busy::default();
        busy.started();
        busy.count_program(&report(
            ActivityOutcome::Failed,
            &format!("{PROGRAM_MISSING}rg has no usable recorded path"),
        ));
        busy.count_program(&report(ActivityOutcome::Failed, "cannot make its folders"));
        busy.count_program(&report(ActivityOutcome::Refused, "3 runs are under way"));
        assert!(busy.idle_for().is_some(), "{busy:?}");
    }

    #[test]
    fn a_running_program_keeps_it_up_until_it_ends() {
        let mut busy = Busy::default();
        busy.started();
        busy.count_program(&report(ActivityOutcome::Allowed, PROCESS_STARTED));
        assert_eq!(busy.idle_for(), None);
        busy.count_program(&report(ActivityOutcome::Allowed, "exit 0"));
        assert!(busy.idle_for().is_some(), "{busy:?}");
        // An end with no start counted (a start before a restart) never goes below none.
        busy.count_program(&report(ActivityOutcome::Allowed, "exit 1"));
        assert!(busy.idle_for().is_some(), "{busy:?}");
    }
}
