//! What the automations' timer keeps right besides the due times ([`crate::automation_scheduler`]):
//!
//! - **The start** ([`Scheduler::begin`]): the runs a closed Papote left open are failed before
//!   anything is admitted; a store that cannot do it is tried again, waiting longer each time,
//!   and nothing starts meanwhile, neither a due run nor **Run now**.
//! - **The wake** of the plugins granted `capability:automation`: one that could not be
//!   started is tried again, waiting longer each time, while it still holds the capability
//!   and has not listed its automations.
//! - **At each tick** ([`Scheduler::upkeep`]): the removed runs' conversations still marked
//!   are disposed of ([`Automations::clean_up`]), the engine closes the runs whose end it
//!   could not write, the broken runs whose history could not be read are failed, the runs' ends the store could not record are written again (by run
//!   id, without telling the plugin a second time), and the facts that hold a run back are
//!   read again: when they changed (a grant, a provider, an agent file, a folder), every
//!   plugin is told its states again ([`Automations::facts_changed`]), and so is each plugin
//!   whose states could not be told before ([`Automations::take_untold`]).

use crate::automation_scheduler::{FactSource, LONGEST_WAIT, Scheduler};
use papote_core::automation::{AutomationRef, Automations, RunEnd, RunFacts, ToTell};
use papote_core::ids::{RunId, WorkspaceSlug};
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard, Weak};
use std::time::Duration;

/// How long the facts read at a tick count, in milliseconds of the clock: within it a tick
/// reads them again only when told they moved ([`Scheduler::facts_moved`]).
const FACTS_EVERY_MS: i64 = 10_000;

/// The ends the store could not record, by run: its automation, and the end to write.
pub(crate) type Unended = HashMap<RunId, (AutomationRef, RunEnd)>;

/// The facts each plugin's automations were last read under, and when.
#[derive(Default)]
pub(crate) struct FactsSeen {
    read_at: Option<Timestamp>,
    by: HashMap<(WorkspaceSlug, PluginId), RunFacts>,
    /// The plugins whose states a change of facts was to tell, but could not be read: told
    /// at the next tick, so the facts already taken in do not hide the change from them.
    untold: HashSet<(WorkspaceSlug, PluginId)>,
}

fn held<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl Scheduler {
    /// Before anything else the scheduler does: the runs left open by a Papote that closed
    /// are failed ("Papote closed during the run"); they are not run again for that, only a
    /// due time starts a run. `Err` while the store could not do it: nothing is admitted
    /// then, and the next call tries again.
    pub(crate) async fn begin(&self) -> Result<(), String> {
        let fail_open = || async {
            let now = self.ports.clock.now();
            let failed = self.ports.store.fail_open_automation_runs(now).await;
            let failed = failed.map_err(|e| e.to_string())?;
            if !failed.is_empty() {
                let n = failed.len();
                eprintln!("papote-server: automations: {n} run(s) were going when Papote closed");
            }
            Ok::<(), String>(())
        };
        self.begun.get_or_try_init(fail_open).await.map(|_| ())
    }

    /// [`Scheduler::begin`] until it succeeds, waiting longer after each failure.
    pub(crate) async fn begin_until_done(&self) {
        let mut wait = self.ports.first_retry;
        while let Err(e) = self.begin().await {
            eprintln!("papote-server: automations: the runs left open could not be failed: {e}");
            tokio::time::sleep(wait).await;
            wait = (wait * 2).min(LONGEST_WAIT);
        }
    }

    /// Starts, in the background, the backend of each plugin granted `capability:automation`:
    /// it lists its automations when it starts, which brings the first look at them. One that
    /// could not be started is tried again ([`wake_until_listed`]). Holders that could not all
    /// be read (a workspace or its plugins unreadable) are read again, waiting longer each
    /// time, until they are; a plugin already woken is not woken twice.
    pub(crate) async fn wake_plugins(&self) {
        let automations = self.ports.automations.clone();
        let facts = self.ports.facts.clone();
        let first = self.ports.first_retry;
        tokio::spawn(async move {
            let (mut woken, mut wait) = (HashSet::new(), first);
            loop {
                let (found, whole) = facts.holders().await;
                for pair in found {
                    if woken.insert(pair.clone()) {
                        let (automations, facts) = (automations.clone(), facts.clone());
                        tokio::spawn(async move {
                            let (ws, plugin) = pair;
                            wake_until_listed(&automations, facts.as_ref(), &ws, &plugin, first)
                                .await;
                        });
                    }
                }
                if whole || automations.upgrade().is_none() {
                    return;
                }
                eprintln!(
                    "papote-server: automations: the plugins to wake could not all be read \
                     (tried again)"
                );
                tokio::time::sleep(wait).await;
                wait = (wait * 2).min(LONGEST_WAIT);
            }
        });
    }

    /// A grant, a provider or an agent may have changed: the next tick reads the facts again,
    /// now.
    pub(crate) fn facts_moved(&self) {
        self.facts_moved.store(true, Ordering::SeqCst);
        self.wake.notify_one();
    }

    /// What each tick keeps right before its look (the module's doc).
    pub(crate) async fn upkeep(&self) {
        let Some(automations) = self.ports.automations.upgrade() else {
            return;
        };
        automations.clean_up().await;
        self.ports.upkeep.close_left().await;
        self.fail_broken_again().await;
        self.end_again(&automations).await;
        self.read_facts_again(&automations).await;
    }

    /// The run `run` of `at` ended as `end`, which the store could not record: kept, and
    /// written again at each tick until it is.
    pub(crate) fn end_later(&self, at: &AutomationRef, run: &RunId, end: RunEnd) {
        held(&self.unended).insert(run.clone(), (at.clone(), end));
    }

    /// Writes again the ends the store could not record. The plugin was sent the run's
    /// `automation.finished` already: only the state is told again.
    async fn end_again(&self, automations: &Automations) {
        let pending: Vec<(RunId, (AutomationRef, RunEnd))> = held(&self.unended)
            .iter()
            .map(|(run, kept)| (run.clone(), kept.clone()))
            .collect();
        for (run, (at, end)) in pending {
            // `false`: ended meanwhile, or gone with its automation; nothing is left to write.
            if self.ports.store.end_automation_run(&run, end).await.is_ok() {
                held(&self.unended).remove(&run);
                let changed = std::slice::from_ref(&at.key);
                automations
                    .notify_changed(&at.workspace, &at.plugin, changed)
                    .await;
            }
        }
    }

    /// Reads the facts of every plugin with automations listed, at most every
    /// [`FACTS_EVERY_MS`] unless they moved, and tells every plugin its states again when
    /// they changed since the last read, or were read for it for the first time; told under
    /// the very facts read and kept, so what the next read is compared with is what was told.
    /// Those whose states could not be read then are told at the next tick, until they are.
    async fn read_facts_again(&self, automations: &Automations) {
        let moved = self.facts_moved.swap(false, Ordering::SeqCst);
        let now = self.ports.clock.now();
        let mut seen = self.facts_seen.lock().await;
        // With those a run's start or end, an approval or a revoke could not tell.
        let mut untold = std::mem::take(&mut seen.untold);
        untold.extend(automations.take_untold());
        let untold: Vec<_> = untold.into_iter().collect();
        let recent = seen
            .read_at
            .is_some_and(|at| (0..FACTS_EVERY_MS).contains(&now.0.saturating_sub(at.0)));
        let mut changed = moved;
        let mut under: Vec<ToTell> = Vec::new();
        if moved || !recent {
            seen.read_at = Some(now);
            let mut by = HashMap::new();
            for pair in automations.listed_pairs() {
                let facts = self.ports.facts.facts(&pair.0, &pair.1).await;
                changed |= seen.by.get(&pair).is_none_or(|before| before != &facts);
                under.push((pair.clone(), Some(facts.clone())));
                by.insert(pair, facts);
            }
            seen.by = by;
        }
        drop(seen);
        let failed = if changed {
            automations.tell_states_under(&under).await
        } else if !untold.is_empty() {
            automations.tell_states(&untold).await
        } else {
            return;
        };
        self.facts_seen.lock().await.untold.extend(failed);
    }
}

/// Wakes `plugin` in `ws`; one that could not be started is tried again, waiting longer each
/// time from `first`, while it still holds `capability:automation` and has not listed its
/// automations since the server started. One started is never started again here. A grant
/// that could not be read is no answer: the wake is tried again.
async fn wake_until_listed(
    automations: &Weak<Automations>,
    facts: &dyn FactSource,
    ws: &WorkspaceSlug,
    plugin: &PluginId,
    first: Duration,
) {
    let mut wait = first;
    loop {
        let Some(service) = automations.upgrade() else {
            return;
        };
        let Err(e) = service.wake(ws, plugin).await else {
            return;
        };
        drop(service);
        eprintln!(
            "papote-server: automations: {plugin} in {ws} could not be started to list its \
             automations (tried again): {e}"
        );
        tokio::time::sleep(wait).await;
        wait = (wait * 2).min(LONGEST_WAIT);
        let Some(service) = automations.upgrade() else {
            return;
        };
        let pair = (ws.clone(), plugin.clone());
        if service.listed_pairs().contains(&pair) {
            return;
        }
        match facts.holds(ws, plugin).await {
            Ok(true) => {}
            Ok(false) => return,
            Err(e) => {
                eprintln!("papote-server: automations: the grant of {plugin} in {ws}: {e}");
            }
        }
    }
}
