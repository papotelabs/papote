//! The `NotificationStore` port: where the bell's notifications are kept between starts.
//! SQLite in `papote-store-sqlite`, in memory in the fakes ([`super::fake`]).
//!
//! Invariants an implementation keeps:
//! - Notifications are ordered by id (ids sort by time); lists are newest first.
//! - Only `read` (from `false` to `true`) and `settled` (from absent to set, on a
//!   `needs-you`) ever change once one is saved.
//! - Removal only takes the oldest (by age, then by count), on insert; the notifications of a
//!   conversation purged for good; and those the person dismissed ([`DismissScope`]), which
//!   always names something: clearing the bell names the newest entry seen, never "all".

use super::{DismissScope, Notification, NotificationCounts, NotificationSettled};
use crate::ids::{CardId, ConversationId, NotificationId, WorkspaceSlug};
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;

/// How many notifications are kept: those raised before `before` go, then all but the newest
/// `max`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationRetention {
    /// Notifications raised before this go.
    pub before: Timestamp,
    /// At most this many newest stay.
    pub max: u32,
}

/// Persistent storage of the bell.
#[async_trait]
pub trait NotificationStore: Send + Sync {
    /// Saves `notification`, then removes what `keep` no longer keeps, in one transaction.
    async fn insert_notification(
        &self,
        notification: &Notification,
        keep: NotificationRetention,
    ) -> Result<(), StoreError>;

    /// Up to `limit` notifications older than `before` (all when `None`), newest first.
    async fn list_notifications(
        &self,
        before: Option<&NotificationId>,
        limit: u32,
    ) -> Result<Vec<Notification>, StoreError>;

    /// How many are unread, and of those how many are `needs-you` without `settled`.
    async fn notification_counts(&self) -> Result<NotificationCounts, StoreError>;

    /// Sets `settled` on the `needs-you` entries about `card` that have none yet. Returns
    /// those it changed, oldest first.
    async fn settle_notifications(
        &self,
        card: &CardId,
        settled: &NotificationSettled,
    ) -> Result<Vec<NotificationId>, StoreError>;

    /// Marks `ids` read. Returns those that were unread, oldest first; an unknown id (pruned,
    /// purged) is passed over.
    async fn mark_notifications_read(
        &self,
        ids: &[NotificationId],
    ) -> Result<Vec<NotificationId>, StoreError>;

    /// Marks read every unread notification `scope` takes. Returns those that were unread,
    /// oldest first.
    async fn mark_all_notifications_read(
        &self,
        scope: &ReadScope,
    ) -> Result<Vec<NotificationId>, StoreError>;

    /// Removes every notification `scope` takes, read or not, in one transaction. Returns
    /// those removed, oldest first; an unknown id is passed over.
    async fn dismiss_notifications(
        &self,
        scope: &DismissScope,
    ) -> Result<Vec<NotificationId>, StoreError>;
}

/// Which notifications `notifications.markAllRead` takes: those matching **every** field
/// given; all of them, in a workspace or outside any, when none is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReadScope {
    /// Only this workspace's.
    pub workspace: Option<WorkspaceSlug>,
    /// Only this conversation's: what opening it reads, the entries the shell has not loaded
    /// included.
    pub conversation: Option<ConversationId>,
}

impl ReadScope {
    /// Whether `notification` is in the scope.
    pub fn takes(&self, notification: &Notification) -> bool {
        self.workspace
            .as_ref()
            .is_none_or(|w| notification.workspace.as_ref() == Some(w))
            && self
                .conversation
                .as_ref()
                .is_none_or(|c| notification.conversation.as_ref() == Some(c))
    }
}
