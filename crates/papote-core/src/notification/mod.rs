//! The person's notifications: the bell, the toasts and (later) the sounds and desktop notices
//! (wiki: MVP scope, row 190).
//!
//! Something the person should hear about raises one [`Notification`]: a `papote.notify` call,
//! a turn that needs them, a turn that finished on their turn, a plugin's `notice`. It is saved
//! ([`NotificationStore`], SQLite) with a read flag, so the bell is the same in every window and
//! after a restart, then sent as the server notification [`NOTIFICATION`] to **every**
//! connection, in a workspace or not. A change of read state is sent the same way, as
//! [`NOTIFICATIONS_READ`]. When the card a `needs-you` entry waits on settles (answered,
//! declined, expired by a stop), the entry takes [`NotificationSettled`] and every connection
//! is told, as [`NOTIFICATIONS_SETTLED`]. The person may remove entries for good
//! ([`DismissScope`]), and every connection is told which went, as [`NOTIFICATIONS_DISMISSED`].
//! [`Notifications`] is the one way to do all four.
//!
//! What the shell makes of each (a toast, a sound, a desktop notice) is its own choice, per
//! [`NotificationKind`]; the core keeps no settings for it.

mod dismissed;
mod service;
mod settled;
mod store;

#[cfg(any(test, feature = "fakes"))]
pub mod fake;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_dismiss;

pub use dismissed::{DismissPlace, DismissScope, NOTIFICATIONS_DISMISSED, NotificationsDismissed};
pub use service::Notifications;
pub use settled::{
    NOTIFICATIONS_SETTLED, NotificationCounts, NotificationSettled, NotificationsSettled,
    settled_of,
};
pub use store::{NotificationRetention, NotificationStore, ReadScope};

use crate::ids::{CardId, ConversationId, NotificationId, WorkspaceSlug};
use crate::notify::NotifyAction;
use crate::plugin::auto_update::PluginAutoUpdated;
use crate::plugin::missing_program::MissingProgram;
use crate::plugin::refused::Refusal;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification that carries a new [`Notification`], to every connection.
pub const NOTIFICATION: &str = "notification";

/// The server notification that carries a [`NotificationsRead`], to every connection.
pub const NOTIFICATIONS_READ: &str = "notifications.read";

/// Most notifications kept: past it the oldest go when a new one is saved.
pub const KEEP_MAX: u32 = 500;

/// Days a notification is kept: older ones go when a new one is saved.
pub const KEEP_DAYS: u32 = 30;

/// Notifications `notifications.list` answers when no `limit` is given.
pub const LIST_DEFAULT: u32 = 50;

/// Most notifications `notifications.list` answers at once.
pub const LIST_MAX: u32 = 200;

/// Most characters of a title the core writes itself (a conversation's title).
pub const TITLE_MAX: usize = 120;

/// Most characters of a body the core writes itself (a card's text, an answer's start).
pub const BODY_MAX: usize = 300;

/// What raised a notification, so the shell decides per event what to do with it (a toast, a
/// sound, a desktop notice).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum NotificationKind {
    /// An agent called `papote.notify`; `card` is its `notification` card.
    Notify,
    /// A turn is suspended on a card that waits for the person (a question, a confirmation,
    /// an add-plugin, a paused budget, a failed turn); `card` is that card.
    NeedsYou,
    /// A turn ended and it is the person's turn. Not raised when the person stopped it.
    TurnFinished,
    /// A plugin's `notice` (today a refusal outside any turn); `refused` says what.
    Notice,
    /// The auto-update policy updated a plugin by itself; `pluginUpdated` says which, for
    /// **Undo** (`plugin.undoInstall`). Instance-wide: no workspace.
    PluginUpdated,
}

/// One entry of the bell, as saved and as sent (`notification` params, an item of
/// `notifications.list`). Never changes once raised but for `read` and, on a `needs-you`,
/// `settled` (each set once).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NotificationParams")]
pub struct Notification {
    /// Its id; sorts by time.
    pub id: NotificationId,
    /// The workspace it happened in; absent outside any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
    /// The conversation it is about, if any (all but a `notice`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation: Option<ConversationId>,
    /// The card it is about: the `notification` card of a `notify`, the card a `needs-you`
    /// waits on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub card: Option<CardId>,
    /// What raised it.
    pub kind: NotificationKind,
    /// One line: the agent's title for a `notify`, the conversation's title for a turn, the
    /// notice's title.
    pub title: String,
    /// More, plain text, when there is any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub body: Option<String>,
    /// A `notify`'s button, as the agent gave it: run only when the person presses it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub action: Option<NotifyAction>,
    /// A `notice` about a refusal: what was refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub refused: Option<Refusal>,
    /// A `notice` that the secret store is locked: the bell offers **Unlock**, as the toast
    /// did ([`crate::view::Notice::secret_store_locked`]). `false` when absent.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub secret_store_locked: bool,
    /// A `notice` that a plugin could not run a granted program: the bell offers **Detect
    /// again**, as the toast did ([`crate::view::Notice::program_missing`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub program_missing: Option<MissingProgram>,
    /// A `plugin-updated`: the update applied, for **Undo**.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin_updated: Option<PluginAutoUpdated>,
    /// When it was raised.
    pub at: Timestamp,
    /// Whether the person has read it (`notifications.markRead`, `markAllRead`).
    pub read: bool,
    /// A `needs-you`'s card once it settled; absent while it waits, and on other kinds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub settled: Option<NotificationSettled>,
}

/// What a raiser says; [`Notifications::raise`] adds the id, the time and `read: false`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewNotification {
    /// See [`Notification::kind`].
    pub kind: NotificationKind,
    /// See [`Notification::title`].
    pub title: String,
    /// See [`Notification::body`].
    pub body: Option<String>,
    /// See [`Notification::workspace`].
    pub workspace: Option<WorkspaceSlug>,
    /// See [`Notification::conversation`].
    pub conversation: Option<ConversationId>,
    /// See [`Notification::card`].
    pub card: Option<CardId>,
    /// See [`Notification::action`].
    pub action: Option<NotifyAction>,
    /// See [`Notification::refused`].
    pub refused: Option<Refusal>,
    /// See [`Notification::secret_store_locked`].
    pub secret_store_locked: bool,
    /// See [`Notification::program_missing`].
    pub program_missing: Option<MissingProgram>,
    /// See [`Notification::plugin_updated`].
    pub plugin_updated: Option<PluginAutoUpdated>,
}

impl NewNotification {
    /// A notification of `kind` titled `title`, about nothing yet.
    pub fn new(kind: NotificationKind, title: impl Into<String>) -> Self {
        Self {
            kind,
            title: title.into(),
            body: None,
            workspace: None,
            conversation: None,
            card: None,
            action: None,
            refused: None,
            secret_store_locked: false,
            program_missing: None,
            plugin_updated: None,
        }
    }
}

/// `notifications.read` params, and the result of `notifications.markRead` and
/// `notifications.markAllRead`: which notifications became read, and how many are still
/// unread, so every window's bell follows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NotificationsReadParams")]
pub struct NotificationsRead {
    /// Those that were unread and are read now (never more than [`KEEP_MAX`]); empty when
    /// nothing changed, and then nothing is sent.
    pub ids: Vec<NotificationId>,
    /// Unread notifications left, of every workspace and outside any.
    pub unread: u32,
    /// Of those, the `needs-you` ones whose card still waits: the badge turns red on them.
    pub needs_you: u32,
}

/// `notifications.list` result: a page, newest first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NotificationsListResult")]
pub struct NotificationPage {
    /// Newest first.
    pub notifications: Vec<Notification>,
    /// Unread notifications, of every workspace and outside any (not only this page's).
    pub unread: u32,
    /// Of those, the `needs-you` ones whose card still waits: the badge turns red on them.
    pub needs_you: u32,
    /// Whether older ones are kept: ask again with `before` the last one's id.
    pub more: bool,
}

/// `text` cut to at most `max` characters, `…` ending a cut one, and on one line when
/// `one_line` (line breaks become spaces). `None` when nothing is left.
pub fn clip(text: &str, max: usize, one_line: bool) -> Option<String> {
    let text = text.trim();
    let text: String = if one_line {
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    } else {
        text.to_owned()
    };
    if text.is_empty() {
        return None;
    }
    if text.chars().count() <= max {
        return Some(text);
    }
    let kept: String = text.chars().take(max.saturating_sub(1)).collect();
    Some(format!("{}…", kept.trim_end()))
}
