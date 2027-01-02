//! One provider checked again for a plugin ([`ProviderAdmin::detect_one`]): a plugin's
//! `provider.detect`, and the `refresh` of its `provider.status`. One way for both, per provider:
//! - **Merged**: a request while that provider's check runs joins it, however many come. That
//!   check may have read the provider before the change the request follows, so one more check
//!   is set for the end of the gap, for all of them, and they are answered pending.
//! - **Spaced**: a check starts at most once per [`DETECT_GAP`]. A request sooner than that
//!   after the last start runs nothing now: one check is set for the end of the gap (or, when
//!   the check before outlasts it, for when that one ends), and every request until then is
//!   merged into it. So a plugin asking in a loop has Papote check its provider once per gap,
//!   and a change made during or right after a check is still picked up.
//!
//! A check runs in a task of its own ([`crate::joined_task`]): a caller waits for it until its
//! deadline only, and what it finds is applied and told to every window
//! ([`ProviderAdmin::on_change`]) whether or not anyone still waits.

use crate::joined_task::{self, Running};
use crate::provider_admin::ProviderAdmin;
use papote_core::plugin::provider_detect::DETECT_GAP_MS;
use papote_core::provider_pick::Picked;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;
use tokio::time::Instant;

/// The least time between the starts of two checks of one provider asked by plugins.
pub const DETECT_GAP: Duration = Duration::from_millis(DETECT_GAP_MS);

/// What became of a request.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    /// The check this request started ran, and what it found is applied.
    Done,
    /// A check for it runs later (it joined one running, or came within the gap), or the check
    /// outlasted the caller's deadline: applied then.
    Pending,
}

/// The checks of each provider asked by plugins. One per server, shared by every runner, so the
/// gap holds across plugins and workspaces.
#[derive(Clone)]
pub struct ProviderRefresh {
    inner: Arc<Inner>,
}

struct Inner {
    admin: Arc<ProviderAdmin>,
    slots: Mutex<HashMap<&'static str, Slot>>,
}

/// One provider's checks.
#[derive(Default)]
struct Slot {
    /// When its last check started.
    started: Option<Instant>,
    /// Its check under way, which a request joins.
    running: Option<Running>,
    /// A check is set for the end of the gap.
    scheduled: bool,
    /// How its last check ended: `Err` with why it could not be applied.
    last: Option<Result<(), String>>,
}

impl ProviderRefresh {
    /// Over `admin`, which checks and applies.
    pub fn new(admin: Arc<ProviderAdmin>) -> Self {
        Self {
            inner: Arc::new(Inner {
                admin,
                slots: Mutex::default(),
            }),
        }
    }

    /// Checks `provider` again as the module says, waiting until `deadline` at most. `Err`:
    /// the check this request waited for could not be applied (nothing changed), in words
    /// that hold no key.
    pub async fn refresh(&self, provider: Picked, deadline: Instant) -> Result<Refreshed, String> {
        let (wait, follow_up) = {
            let mut slots = self.inner.lock();
            let slot = slots.entry(provider.id()).or_default();
            if let Some(running) = &slot.running {
                // It may have read the provider before the change this request follows: one
                // more check at the end of the gap, for every request that joins it.
                let running = running.clone();
                if !slot.scheduled {
                    slot.scheduled = true;
                    let at = slot.started.unwrap_or_else(Instant::now) + DETECT_GAP;
                    schedule(self.inner.clone(), provider, at);
                }
                (Some(running), true)
            } else if slot.scheduled {
                (None, true)
            } else if let Some(at) = slot.started.filter(|t| t.elapsed() < DETECT_GAP) {
                slot.scheduled = true;
                schedule(self.inner.clone(), provider, at + DETECT_GAP);
                (None, true)
            } else {
                (Some(start(&self.inner, slot, provider)), false)
            }
        };
        let Some(running) = wait else {
            return Ok(Refreshed::Pending);
        };
        if !running.ended_by(deadline).await {
            return Ok(Refreshed::Pending);
        }
        let slots = self.inner.lock();
        match slots.get(provider.id()).and_then(|s| s.last.clone()) {
            Some(Err(why)) => Err(why),
            _ if follow_up => Ok(Refreshed::Pending),
            _ => Ok(Refreshed::Done),
        }
    }
}

impl Inner {
    fn lock(&self) -> MutexGuard<'_, HashMap<&'static str, Slot>> {
        // A panic while holding it leaves the map usable: each slot is whole between writes.
        self.slots.lock().unwrap_or_else(|p| p.into_inner())
    }
}

/// Starts `provider`'s check now, `slot` being its own (held by the caller, so the check's end,
/// which takes the same lock, comes after `running` is set).
fn start(inner: &Arc<Inner>, slot: &mut Slot, provider: Picked) -> Running {
    slot.started = Some(Instant::now());
    let (work, end) = (inner.clone(), inner.clone());
    let running = joined_task::spawn(
        async move {
            let applied = work.admin.detect_one(provider).await;
            applied
                .map(|_| ())
                .map_err(|e| format!("the detection of {provider} could not be applied: {e}"))
        },
        move |out: Option<Result<(), String>>| {
            let out = out.unwrap_or_else(|| Err(format!("the detection of {provider} stopped")));
            if let Err(why) = &out {
                eprintln!("papote-server: {why}");
            }
            let mut slots = end.lock();
            let slot = slots.entry(provider.id()).or_default();
            slot.running = None;
            slot.last = Some(out);
        },
    );
    slot.running = Some(running.clone());
    running
}

/// Starts `provider`'s check at `at`, for the requests merged until then; when the check it
/// follows still runs then (it outlasted the gap), as soon as that one ends.
fn schedule(inner: Arc<Inner>, provider: Picked, at: Instant) {
    tokio::spawn(async move {
        tokio::time::sleep_until(at).await;
        loop {
            let running = {
                let mut slots = inner.lock();
                let slot = slots.entry(provider.id()).or_default();
                match &slot.running {
                    Some(running) => running.clone(),
                    None => {
                        slot.scheduled = false;
                        start(&inner, slot, provider);
                        return;
                    }
                }
            };
            running.ended_by(Instant::now() + FOLLOW_WAIT).await;
        }
    });
}

/// How long a set check waits, at a time, for the one it follows to end.
const FOLLOW_WAIT: Duration = Duration::from_secs(60);

#[cfg(test)]
#[path = "provider_refresh_tests.rs"]
mod tests;
