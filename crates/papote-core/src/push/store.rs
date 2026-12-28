//! The `PushStore` port: where the Web Push subscriptions are kept between starts (SQLite in
//! `papote-store-sqlite`).
//!
//! Invariants an implementation keeps:
//! - One subscription per endpoint, and at most the `max` given to a save: the one longest
//!   unused goes, in the transaction of the save.
//! - A removal for a push service's "gone" names the endpoint that was sent to: a subscription
//!   saved again since (another endpoint, or the same under a new id) survives it.
//! - The fingerprint of the access key is kept beside them; a changed one drops them all, in
//!   one transaction with the new fingerprint.

use super::{PushPrefs, PushSubscription};
use crate::ids::PushSubscriptionId;
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;

/// Persistent storage of the Web Push subscriptions.
#[async_trait]
pub trait PushStore: Send + Sync {
    /// Saves `subscription`, in one transaction: first removes the one `replaces` names (the
    /// browser's previous subscription) and any with the same endpoint, then inserts it, then
    /// drops the longest unused others while more than `max` are kept. Returns the ids removed.
    async fn save_push_subscription(
        &self,
        subscription: &PushSubscription,
        replaces: Option<&PushSubscriptionId>,
        max: u32,
    ) -> Result<Vec<PushSubscriptionId>, StoreError>;

    /// Every subscription kept, oldest first. One whose row no longer reads is skipped (and
    /// said on the error output), never failing the others.
    async fn push_subscriptions(&self) -> Result<Vec<PushSubscription>, StoreError>;

    /// One subscription; `None` when it is not kept.
    async fn push_subscription(
        &self,
        id: &PushSubscriptionId,
    ) -> Result<Option<PushSubscription>, StoreError>;

    /// Sets the preferences of `id`, used at `at`; whether it is kept.
    async fn set_push_prefs(
        &self,
        id: &PushSubscriptionId,
        prefs: &PushPrefs,
        at: Timestamp,
    ) -> Result<bool, StoreError>;

    /// Notes that a push reached `id` at `at`.
    async fn touch_push_subscription(
        &self,
        id: &PushSubscriptionId,
        at: Timestamp,
    ) -> Result<(), StoreError>;

    /// Removes `ids`; how many were kept.
    async fn delete_push_subscriptions(
        &self,
        ids: &[PushSubscriptionId],
    ) -> Result<usize, StoreError>;

    /// Removes `id` only while it still has `endpoint`: what a push service's 404 or 410 for
    /// that endpoint removes. Whether it was removed.
    async fn delete_push_subscription_at(
        &self,
        id: &PushSubscriptionId,
        endpoint: &str,
    ) -> Result<bool, StoreError>;

    /// Removes every subscription; how many were kept.
    async fn delete_all_push_subscriptions(&self) -> Result<usize, StoreError>;

    /// Compares `fingerprint` (of the access key, never the key) with the one kept: when it
    /// differs, or none was kept, every subscription is removed and `fingerprint` kept, in one
    /// transaction. Whether subscriptions were removed for it.
    async fn check_push_key(&self, fingerprint: &str) -> Result<bool, StoreError>;
}
