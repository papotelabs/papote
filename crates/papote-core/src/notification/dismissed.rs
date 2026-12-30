//! Entries the person removed from the bell for good (`notifications.dismiss`): gone from the
//! store, from every window and after a restart, read or not. Unlike a read, a dismissal
//! leaves nothing behind: a card that settles afterwards finds no entry to mark.

use crate::ids::{ConversationId, NotificationId, WorkspaceSlug};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification that carries a [`NotificationsDismissed`], to every connection.
pub const NOTIFICATIONS_DISMISSED: &str = "notifications.dismissed";

/// Which entries a dismissal removes. Always names something: even clearing the whole bell
/// ([`Self::Through`]) names the newest entry the person saw, so a call that names nothing can
/// never clear it, and an entry raised after the person looked stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DismissScope {
    /// These entries; an unknown one (pruned, purged, dismissed already) is passed over.
    Ids(Vec<NotificationId>),
    /// Every entry of this conversation, read or unread.
    Conversation(ConversationId),
    /// Every entry of `place`, read or unread, whose id is `through` or older (ids sort by
    /// time). `through` itself need not be kept any more.
    Through {
        /// The newest entry the person saw.
        through: NotificationId,
        /// Whose entries.
        place: DismissPlace,
    },
}

/// Whose entries a [`DismissScope::Through`] removes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DismissPlace {
    /// Every one, in a workspace or outside any.
    Everywhere,
    /// Only this workspace's.
    Workspace(WorkspaceSlug),
    /// Only those outside any workspace.
    OutsideWorkspaces,
}

impl DismissPlace {
    /// Whether `notification` belongs here.
    pub fn holds(&self, notification: &super::Notification) -> bool {
        match self {
            Self::Everywhere => true,
            Self::Workspace(w) => notification.workspace.as_ref() == Some(w),
            Self::OutsideWorkspaces => notification.workspace.is_none(),
        }
    }
}

impl DismissScope {
    /// Whether `notification` is one this scope removes.
    pub fn takes(&self, notification: &super::Notification) -> bool {
        match self {
            Self::Ids(ids) => ids.contains(&notification.id),
            Self::Conversation(c) => notification.conversation.as_ref() == Some(c),
            Self::Through { through, place } => {
                &notification.id <= through && place.holds(notification)
            }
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
