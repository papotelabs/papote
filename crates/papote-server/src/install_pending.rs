//! The install plans shown and not yet confirmed: each keeps the package `plugin.installPlan`
//! read (its unpacked candidate), so `plugin.install` applies it without reading the folder or
//! zip again. A plan is taken once; one never taken is dropped after [`PLAN_TTL`], and past
//! [`MAX_PENDING`] the oldest goes first, so forgotten plans never pile up on disk.
//!
//! Dropping a plan removes its candidate folder, which is blocking: it is done on the blocking
//! threads.

use papote_core::ids::{IdGen, InstallPlanId};
use papote_core::plugin::install_plan::InstallPlan;
use papote_core::time::{Clock, Timestamp};
use papote_plugin_host::installed::Package;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

/// How long a plan waits for `plugin.install`: ten minutes, time to read the store page.
pub const PLAN_TTL: Duration = Duration::from_secs(10 * 60);
/// Most plans kept at once: each may hold up to 512 MiB unpacked.
pub const MAX_PENDING: usize = 8;

/// A plan shown, with the package it was made from.
#[derive(Debug)]
pub struct Pending {
    /// The package read, its candidate unpacked.
    pub package: Package,
    /// The plan as shown: `plugin.install` applies exactly this one.
    pub plan: InstallPlan,
    /// The `papote` range of the source's record the plan was made with (none for a file):
    /// the install is checked against the same scope.
    pub papote_range: Option<String>,
}

/// The plans waiting for `plugin.install`.
pub struct PendingInstalls {
    plans: Mutex<BTreeMap<InstallPlanId, Pending>>,
    /// Held from an install or an Undo until it is in force, so a confirmed install and one the
    /// auto-update policy applies never interleave (the installer's own lock covers the write
    /// alone, not the reload and the notifications after it).
    changing: tokio::sync::Mutex<()>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
    ttl: Duration,
}

impl PendingInstalls {
    /// No plan yet; ids from `ids` (sorted by creation, so the first is the oldest), dates
    /// from `clock`.
    pub fn new(clock: Arc<dyn Clock>, ids: Arc<dyn IdGen>) -> Arc<Self> {
        Self::with_ttl(clock, ids, PLAN_TTL)
    }

    /// [`PendingInstalls::new`] whose plans live `ttl` (tests use a short one).
    pub fn with_ttl(clock: Arc<dyn Clock>, ids: Arc<dyn IdGen>, ttl: Duration) -> Arc<Self> {
        Arc::new(Self {
            plans: Mutex::new(BTreeMap::new()),
            changing: tokio::sync::Mutex::new(()),
            clock,
            ids,
            ttl,
        })
    }

    /// How long a plan is kept from when it is shown.
    pub fn ttl(&self) -> Duration {
        self.ttl
    }

    /// Now, by the server's clock: an install's date.
    pub fn now(&self) -> Timestamp {
        self.clock.now()
    }

    fn lock(&self) -> MutexGuard<'_, BTreeMap<InstallPlanId, Pending>> {
        self.plans.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Keeps `pending` under a new id until it is taken or expires; returns the id and when it
    /// expires. Call it within the runtime: the expiry is a task.
    pub fn keep(self: &Arc<Self>, pending: Pending) -> (InstallPlanId, Timestamp) {
        let id = InstallPlanId::generate(self.ids.as_ref());
        let ttl_ms = i64::try_from(self.ttl.as_millis()).unwrap_or(i64::MAX);
        let expires = Timestamp(self.clock.now().0.saturating_add(ttl_ms));
        let evicted = {
            let mut plans = self.lock();
            plans.insert(id.clone(), pending);
            let mut evicted = Vec::new();
            while plans.len() > MAX_PENDING {
                evicted.extend(plans.pop_first().map(|(_, p)| p));
            }
            evicted
        };
        drop_off_thread(evicted);
        let weak: Weak<Self> = Arc::downgrade(self);
        let (key, ttl) = (id.clone(), self.ttl);
        tokio::spawn(async move {
            tokio::time::sleep(ttl).await;
            if let Some(this) = weak.upgrade() {
                drop_off_thread(this.take(&key).into_iter().collect());
            }
        });
        (id, expires)
    }

    /// Waits for the change under way, if any, and holds off the next until dropped.
    pub async fn one_change(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.changing.lock().await
    }

    /// The plan `id`, taken out: `None` when it was taken already or expired.
    pub fn take(&self, id: &InstallPlanId) -> Option<Pending> {
        self.lock().remove(id)
    }

    /// How many plans wait.
    pub fn len(&self) -> usize {
        self.lock().len()
    }

    /// Whether none waits.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Drops `plans` (removing their candidate folders) on the blocking threads.
fn drop_off_thread(plans: Vec<Pending>) {
    if !plans.is_empty() {
        tokio::task::spawn_blocking(move || drop(plans));
    }
}

#[cfg(test)]
#[path = "install_pending_tests.rs"]
mod tests;
