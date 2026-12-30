//! Entries the person removed from the bell for good (`notifications.dismiss`): gone from the
//! store, from every window and after a restart, read or not. Unlike a read, a dismissal
//! leaves nothing behind: a card that settles afterwards finds no entry to mark.

use crate::ids::{ConversationId, NotificationId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification that carries a [`NotificationsDismissed`], to every connection.
pub const NOTIFICATIONS_DISMISSED: &str = "notifications.dismissed";

/// Which entries a dismissal removes. Always names something: there is no "every entry", so
/// a call that names nothing can never clear the bell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DismissScope {
    /// These entries; an unknown one (pruned, purged, dismissed already) is passed over.
    Ids(Vec<NotificationId>),
    /// Every entry of this conversation, read or unread.
    Conversation(ConversationId),
}

impl DismissScope {
    /// Whether `notification` is one this scope removes.
    pub fn takes(&self, notification: &super::Notification) -> bool {
        match self {
            Self::Ids(ids) => ids.contains(&notification.id),
            Self::Conversation(c) => notification.conversation.as_ref() == Some(c),
        }
    }
}

/// `notifications.dismissed` params, and the result of `notifications.dismiss`: which entries
/// were removed, and the counts left, so every window's bell follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NotificationsDismissedParams")]
pub struct NotificationsDismissed {
    /// The entries removed, oldest first; empty when none was, and then nothing is sent.
    pub ids: Vec<NotificationId>,
    /// Unread notifications left, of every workspace and outside any.
    pub unread: u32,
    /// Of those, the `needs-you` ones whose card still waits: the badge turns red on them.
    pub needs_you: u32,
}
