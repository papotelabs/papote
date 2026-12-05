//! The auto-update policy at work (wiki: Updates and distribution › Updates and the policy, row
//! 203 step 11): after the offers are worked out again, the offers the policy takes are applied
//! by the server itself, through the same plan and install as the person's **Update**.
//!
//! **When:** one background task ([`start`]) runs a pass each time it is woken: after every
//! [`crate::updates_methods::announce_updates`] (a source check ended, an install, an Undo, a
//! source changed), after `plugin.updateSettings` (a more permissive policy takes the offers
//! already there), and when a conversation is let go while an update waits for the turns to
//! end ([`AutoUpdates::release_hook`], row 203 D11). Wakes during a pass make one more pass
//! after it: never two passes, so never two automatic updates of one plugin, at once; and each
//! install, the person's ones too, holds [`crate::install_pending::PendingInstalls::one_change`].
//!
//! **Each offer** the policy takes ([`policy_applies`]):
//! 1. **Deferred** while a turn is in progress in a workspace where the plugin is added
//!    ([`papote_core::engine::Engine::turn_in_progress_where_added`]); tried again when a
//!    conversation is let go, and at the next pass.
//! 2. **Planned** as `plugin.sourcePlan { source, plugin, version: offered }` would, the plan not
//!    kept among the person's. A plan that fails (a source unreachable now) leaves the offer
//!    for the next pass.
//! 3. **Left for the person** when the plan has problems or conflicts, adds a permission ("added
//!    permissions always ask") or is not an update ([`left_for_the_person`]): it stays an offer,
//!    and that version is not downloaded again by later passes.
//! 4. **Applied**, the turns checked once more first: `plugin.autoUpdated`, then
//!    `plugin.installedChanged` (and `plugin.reloaded`), then one bell entry `plugin-updated`
//!    with what Undo needs.
//!
//! **Off** while plugin updates are (`updates` or `remoteMarketplace` off, Settings ›
//! Experimental): a pass then does nothing.

use crate::install_pending::Pending;
use crate::methods::App;
use crate::rpc::RpcError;
use crate::source_install_rpc::PluginSourcePlanParams;
use crate::sources_methods::PluginSources;
use crate::updates_methods::offers_now;
use papote_core::engine::turn_watch::ReleaseHook;
use papote_core::notification::{NewNotification, NotificationKind};
use papote_core::plugin::auto_update::{
    LeftForThePerson, PluginAutoUpdated, bell_title, left_for_the_person, policy_applies,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::sources::PluginUpdatePolicy;
use papote_core::plugin::updates::UpdateOffer;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use tokio::sync::Notify;

/// What the policy is waiting on, and what wakes it. One per server, in [`PluginSources`].
#[derive(Debug, Default)]
pub struct AutoUpdates {
    wake: Notify,
    /// Plugins whose update waits for the turns to end.
    deferred: Mutex<BTreeSet<PluginId>>,
    /// Offers (plugin, version) whose plan was left for the person: not downloaded again.
    left: Mutex<BTreeSet<(PluginId, String)>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    // A set stays whole even if a holder panicked.
    m.lock().unwrap_or_else(|p| p.into_inner())
}

impl AutoUpdates {
    /// Asks for a pass; one asked during a pass runs after it.
    pub fn wake(&self) {
        self.wake.notify_one();
    }

    /// The engine's hook: a conversation let go wakes a pass when an update waits on turns.
    pub fn release_hook(self: &Arc<Self>) -> ReleaseHook {
        let weak = Arc::downgrade(self);
        Arc::new(move || {
            if let Some(auto) = weak.upgrade() {
                if !lock(&auto.deferred).is_empty() {
                    auto.wake();
                }
            }
        })
    }

    /// The plugins whose update waits for the turns to end.
    pub fn deferred(&self) -> Vec<PluginId> {
        lock(&self.deferred).iter().cloned().collect()
    }

    fn defer(&self, plugin: &PluginId) {
        lock(&self.deferred).insert(plugin.clone());
    }

    pub(crate) fn was_left(&self, offer: &UpdateOffer) -> bool {
        lock(&self.left).contains(&key(offer))
    }

    fn leave(&self, offer: &UpdateOffer) {
        lock(&self.left).insert(key(offer));
    }

    /// Keeps only what this pass still waits on, and forgets left offers no longer offered.
    fn after_pass(&self, deferred: BTreeSet<PluginId>, offers: &[UpdateOffer]) {
        *lock(&self.deferred) = deferred;
        let offered: BTreeSet<_> = offers.iter().map(key).collect();
        lock(&self.left).retain(|k| offered.contains(k));
    }
}

fn key(offer: &UpdateOffer) -> (PluginId, String) {
    (offer.plugin.clone(), offer.offered.clone())
}

/// Starts the task that runs a pass each time `app`'s policy is woken. Nothing without plugin
/// sources or outside a runtime; it ends with the server.
pub(crate) fn start(app: Weak<App>, auto: Arc<AutoUpdates>) {
    let Ok(runtime) = tokio::runtime::Handle::try_current() else {
        return;
    };
    runtime.spawn(async move {
        loop {
            auto.wake.notified().await;
            let Some(app) = app.upgrade() else {
                return;
            };
            app.auto_update_pass().await;
        }
    });
}

/// What became of one offer.
enum Outcome {
    Applied,
    Deferred,
    Left(LeftForThePerson),
}

impl App {
    /// One pass over the offers (see the module).
    async fn auto_update_pass(&self) {
        let Some(sources) = self.sources.clone() else {
            return;
        };
        if !self.experimental.now().plugin_updates() {
            return;
        }
        let policy = policy(&sources).await;
        let offers = match offers_now(&sources, self.installed.as_ref()).await {
            Ok(now) => now.offers,
            Err(e) => {
                eprintln!("papote-server: auto-update: {}", e.message);
                return;
            }
        };
        let mut deferred = BTreeSet::new();
        let mut newly_left = false;
        for offer in offers.iter().filter(|o| policy_applies(policy, o)) {
            if sources.auto.was_left(offer) {
                continue;
            }
            match self.auto_update(&sources, offer).await {
                Ok(Outcome::Deferred) => {
                    deferred.insert(offer.plugin.clone());
                }
                Ok(Outcome::Applied) => {}
                Ok(Outcome::Left(why)) => {
                    newly_left = true;
                    eprintln!(
                        "papote-server: auto-update: {} {} is left for the person: {why:?}",
                        offer.plugin, offer.offered
                    );
                }
                Err(e) => eprintln!(
                    "papote-server: auto-update: {} {}: {}",
                    offer.plugin, offer.offered, e.message
                ),
            }
        }
        sources.auto.after_pass(deferred, &offers);
        if newly_left {
            // D22: a plan found to need the person is no longer `automatic`: tell the windows.
            self.spawn_announce_updates();
        }
    }

    async fn auto_update(
        &self,
        sources: &PluginSources,
        offer: &UpdateOffer,
    ) -> Result<Outcome, RpcError> {
        if self.turns_hold(sources, &offer.plugin).await? {
            return Ok(Outcome::Deferred);
        }
        let planned = self
            .source_plan(&PluginSourcePlanParams {
                source: offer.source.to_string(),
                plugin: offer.plugin.to_string(),
                version: Some(offer.offered.clone()),
            })
            .await?;
        let pending = planned.pending;
        if let Some(why) = left_for_the_person(&pending.plan) {
            sources.auto.leave(offer);
            drop_off_thread(pending);
            return Ok(Outcome::Left(why));
        }
        // The download took a while: a turn may have started meanwhile.
        if self.turns_hold(sources, &offer.plugin).await? {
            drop_off_thread(pending);
            return Ok(Outcome::Deferred);
        }
        let updated = PluginAutoUpdated {
            plugin: offer.plugin.clone(),
            name: pending.plan.name.clone(),
            from: pending
                .plan
                .replaces
                .clone()
                .unwrap_or_else(|| offer.installed.clone()),
            to: pending.plan.version.clone(),
            source: offer.source.clone(),
            change: offer.change,
            security: offer.security,
        };
        self.apply_pending(pending, Some(&updated)).await?;
        let entry = NewNotification {
            plugin_updated: Some(updated.clone()),
            ..NewNotification::new(
                NotificationKind::PluginUpdated,
                bell_title(&updated.name, offer),
            )
        };
        if let Err(e) = self.notifications.raise(entry).await {
            eprintln!("papote-server: auto-update: the bell: {e}");
        }
        Ok(Outcome::Applied)
    }

    /// Whether a turn in progress holds `plugin`'s update back; noted at once, so a turn
    /// ending during this pass wakes the next one.
    async fn turns_hold(
        &self,
        sources: &PluginSources,
        plugin: &PluginId,
    ) -> Result<bool, RpcError> {
        let busy = self.engine.turn_in_progress_where_added(plugin).await?;
        if busy {
            sources.auto.defer(plugin);
        }
        Ok(busy)
    }
}

/// The policy saved now; Ask when the file cannot be read.
pub(crate) async fn policy(sources: &PluginSources) -> PluginUpdatePolicy {
    let store = sources.store.clone();
    tokio::task::spawn_blocking(move || store.read().file.updates.policy)
        .await
        .unwrap_or_default()
}

/// Drops a plan not applied (removing its candidate folder) on the blocking threads.
fn drop_off_thread(pending: Pending) {
    tokio::task::spawn_blocking(move || drop(pending));
}
