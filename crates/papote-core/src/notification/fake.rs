//! A [`NotificationStore`] in memory, for tests here and in other crates (feature `fakes`). It
//! keeps the port's invariants the way the SQLite store does.

use super::{
    DismissScope, Notification, NotificationCounts, NotificationKind, NotificationRetention,
    NotificationSettled, NotificationStore, ReadScope,
};
use crate::ids::{CardId, NotificationId};
use crate::store::StoreError;
use async_trait::async_trait;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// The bell's store in memory. `fail_writes` makes the next writes fail, as a locked database
/// would.
#[derive(Debug, Default)]
pub struct MemoryNotificationStore {
    rows: Mutex<BTreeMap<NotificationId, Notification>>,
    fail: AtomicBool,
}

impl MemoryNotificationStore {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<NotificationId, Notification>> {
        // A test that panicked while holding the lock already failed; keep going with the data.
        self.rows.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// Makes writes fail (`true`) or succeed again.
    pub fn fail_writes(&self, fail: bool) {
        self.fail.store(fail, Ordering::SeqCst);
    }

    /// Everything kept, oldest first.
    pub fn all(&self) -> Vec<Notification> {
        self.lock().values().cloned().collect()
    }

    fn check(&self) -> Result<(), StoreError> {
        if self.fail.load(Ordering::SeqCst) {
            Err(StoreError::Backend(
                "the fake store fails its writes".into(),
            ))
        } else {
            Ok(())
        }
    }

    fn mark(
        &self,
        pick: impl Fn(&Notification) -> bool,
    ) -> Result<Vec<NotificationId>, StoreError> {
        self.check()?;
        let mut rows = self.lock();
        let mut changed = Vec::new();
        for n in rows.values_mut().filter(|n| !n.read && pick(n)) {
            n.read = true;
            changed.push(n.id.clone());
        }
        Ok(changed)
    }
}

#[async_trait]
impl NotificationStore for MemoryNotificationStore {
    async fn insert_notification(
        &self,
        notification: &Notification,
        keep: NotificationRetention,
    ) -> Result<(), StoreError> {
        self.check()?;
        let mut rows = self.lock();
        rows.insert(notification.id.clone(), notification.clone());
        rows.retain(|_, n| n.at >= keep.before);
        while rows.len() > keep.max as usize {
            rows.pop_first();
        }
        Ok(())
    }

    async fn list_notifications(
        &self,
        before: Option<&NotificationId>,
        limit: u32,
    ) -> Result<Vec<Notification>, StoreError> {
        Ok(self
            .lock()
            .values()
            .rev()
            .filter(|n| before.is_none_or(|b| &n.id < b))
            .take(limit as usize)
            .cloned()
            .collect())
    }

    async fn notification_counts(&self) -> Result<NotificationCounts, StoreError> {
        let rows = self.lock();
        let count = |pick: &dyn Fn(&Notification) -> bool| {
            u32::try_from(rows.values().filter(|n| !n.read && pick(n)).count()).unwrap_or(u32::MAX)
        };
        Ok(NotificationCounts {
            unread: count(&|_| true),
            needs_you: count(&|n| n.kind == NotificationKind::NeedsYou && n.settled.is_none()),
        })
    }

    async fn settle_notifications(
        &self,
        card: &CardId,
        settled: &NotificationSettled,
    ) -> Result<Vec<NotificationId>, StoreError> {
        self.check()?;
        let mut changed = Vec::new();
        for n in self.lock().values_mut().filter(|n| {
            n.kind == NotificationKind::NeedsYou
                && n.card.as_ref() == Some(card)
                && n.settled.is_none()
        }) {
            n.settled = Some(settled.clone());
            changed.push(n.id.clone());
        }
        Ok(changed)
    }

    async fn mark_notifications_read(
        &self,
        ids: &[NotificationId],
    ) -> Result<Vec<NotificationId>, StoreError> {
        self.mark(|n| ids.contains(&n.id))
    }

    async fn mark_all_notifications_read(
        &self,
        scope: &ReadScope,
    ) -> Result<Vec<NotificationId>, StoreError> {
        self.mark(|n| scope.takes(n))
    }

    async fn dismiss_notifications(
        &self,
        scope: &DismissScope,
    ) -> Result<Vec<NotificationId>, StoreError> {
        self.check()?;
        let mut rows = self.lock();
        let gone: Vec<NotificationId> = rows
            .values()
            .filter(|n| scope.takes(n))
            .map(|n| n.id.clone())
            .collect();
        for id in &gone {
            rows.remove(id);
        }
        Ok(gone)
    }
}
