//! [`Notifications`]: raises, lists and marks read the bell's notifications, saving each change
//! before it is sent, so a window that lists right after a notification arrives sees it.
//! Each changed entry is sent to every connection: new, read, its card settled, or dismissed.

use super::{
    DismissScope, KEEP_DAYS, KEEP_MAX, LIST_DEFAULT, LIST_MAX, NewNotification, Notification,
    NotificationPage, NotificationRetention, NotificationStore, NotificationsDismissed,
    NotificationsRead, NotificationsSettled, ReadScope, settled_of,
};
use crate::card::Card;
use crate::ids::{IdGen, NotificationId};
use crate::store::StoreError;
use crate::time::{Clock, Timestamp};
use crate::view::EventSink;
use std::sync::Arc;

/// One day in milliseconds, for the age limit.
const DAY_MS: i64 = 24 * 60 * 60 * 1_000;

/// The bell: its store and where its changes are sent. Cheap to share (`Arc`); the engine
/// raises through it, the server's methods list and mark through it.
pub struct Notifications {
    store: Arc<dyn NotificationStore>,
    sink: Arc<dyn EventSink>,
    clock: Arc<dyn Clock>,
    ids: Arc<dyn IdGen>,
}

impl Notifications {
    /// The bell over `store`, sending to `sink` ([`EventSink::notification`] and
    /// [`EventSink::notifications_read`]).
    pub fn new(
        store: Arc<dyn NotificationStore>,
        sink: Arc<dyn EventSink>,
        clock: Arc<dyn Clock>,
        ids: Arc<dyn IdGen>,
    ) -> Self {
        Self {
            store,
            sink,
            clock,
            ids,
        }
    }

    /// Saves a new, unread notification (dropping the oldest past [`KEEP_MAX`] or
    /// [`KEEP_DAYS`]), then sends it. Nothing is sent when the save fails.
    pub async fn raise(&self, new: NewNotification) -> Result<Notification, StoreError> {
        let at = self.clock.now();
        let notification = Notification {
            id: NotificationId::generate(self.ids.as_ref()),
            workspace: new.workspace,
            conversation: new.conversation,
            card: new.card,
            kind: new.kind,
            title: new.title,
            body: new.body,
            action: new.action,
            refused: new.refused,
            secret_store_locked: new.secret_store_locked,
            program_missing: new.program_missing,
            plugin_updated: new.plugin_updated,
            at,
            read: false,
            settled: None,
        };
        let keep = NotificationRetention {
            before: Timestamp(at.0.saturating_sub(i64::from(KEEP_DAYS) * DAY_MS)),
            max: KEEP_MAX,
        };
        self.store.insert_notification(&notification, keep).await?;
        self.sink.notification(notification.clone());
        Ok(notification)
    }

    /// A page, newest first: those older than `before` (from the newest when `None`), at
    /// most `limit` ([`LIST_DEFAULT`] when `None`, never more than [`LIST_MAX`], at least 1).
    pub async fn list(
        &self,
        before: Option<&NotificationId>,
        limit: Option<u32>,
    ) -> Result<NotificationPage, StoreError> {
        let limit = limit.unwrap_or(LIST_DEFAULT).clamp(1, LIST_MAX);
        // One more than asked tells whether there are more.
        let mut notifications = self.store.list_notifications(before, limit + 1).await?;
        let more = notifications.len() > limit as usize;
        notifications.truncate(limit as usize);
        let counts = self.store.notification_counts().await?;
        Ok(NotificationPage {
            notifications,
            unread: counts.unread,
            needs_you: counts.needs_you,
            more,
        })
    }

    /// Marks `ids` read; every connection is told which changed (when any did).
    pub async fn mark_read(&self, ids: &[NotificationId]) -> Result<NotificationsRead, StoreError> {
        let changed = self.store.mark_notifications_read(ids).await?;
        self.told(changed).await
    }

    /// Marks read every notification `scope` takes (a workspace's, a conversation's, or
    /// all); every connection is told which changed (when any did).
    pub async fn mark_all_read(&self, scope: &ReadScope) -> Result<NotificationsRead, StoreError> {
        let changed = self.store.mark_all_notifications_read(scope).await?;
        self.told(changed).await
    }

    /// `card` left `pending`: its `needs-you` entries take its outcome and every connection
    /// is told (when any changed). `None` when it is still pending or no entry is about it.
    pub async fn settle(&self, card: &Card) -> Result<Option<NotificationsSettled>, StoreError> {
        let Some(settled) = settled_of(card, self.clock.now()) else {
            return Ok(None);
        };
        let ids = self.store.settle_notifications(&card.id, &settled).await?;
        if ids.is_empty() {
            return Ok(None);
        }
        let told = NotificationsSettled {
            ids,
            settled,
            needs_you: self.store.notification_counts().await?.needs_you,
        };
        self.sink.notifications_settled(told.clone());
        Ok(Some(told))
    }

    /// Removes for good every entry `scope` takes, read or not; every connection is told which
    /// went (when any did), with the counts left. A card that settles later finds nothing.
    pub async fn dismiss(
        &self,
        scope: &DismissScope,
    ) -> Result<NotificationsDismissed, StoreError> {
        let ids = self.store.dismiss_notifications(scope).await?;
        let counts = self.store.notification_counts().await?;
        let dismissed = NotificationsDismissed {
            ids,
            unread: counts.unread,
            needs_you: counts.needs_you,
        };
        if !dismissed.ids.is_empty() {
            self.sink.notifications_dismissed(dismissed.clone());
        }
        Ok(dismissed)
    }

    async fn told(&self, ids: Vec<NotificationId>) -> Result<NotificationsRead, StoreError> {
        let counts = self.store.notification_counts().await?;
        let read = NotificationsRead {
            ids,
            unread: counts.unread,
            needs_you: counts.needs_you,
        };
        if !read.ids.is_empty() {
            self.sink.notifications_read(read.clone());
        }
        Ok(read)
    }
}
