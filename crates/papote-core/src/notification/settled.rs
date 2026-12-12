//! What became of the card a `needs-you` entry waits on: once the person answers it (or the
//! turn is stopped and it expires), the entry no longer needs them. The bell shows the outcome
//! ("✓ Answered: …") and its red count drops, whether or not the entry itself was read.

use super::{BODY_MAX, clip};
use crate::card::{Card, CardOutcome, CardStatus};
use crate::ids::NotificationId;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification that carries a [`NotificationsSettled`], to every connection.
pub const NOTIFICATIONS_SETTLED: &str = "notifications.settled";

/// A `needs-you` entry's card once it left `pending`: set on the entry when the card settles,
/// never changed after.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct NotificationSettled {
    /// The card's status: `answered`, `declined`, or `expired` (the turn was stopped).
    pub status: CardStatus,
    /// When the card settled.
    pub at: Timestamp,
    /// The person's own words, one line, at most 300 characters: a question's answers, a
    /// decline's reason. Absent when they gave none (a button, a stop).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub summary: Option<String>,
}

/// `notifications.settled` params: the `needs-you` entries whose card settled, and how many
/// still need the person, so every window's bell follows. Read state is untouched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "NotificationsSettledParams")]
pub struct NotificationsSettled {
    /// The entries that took `settled` (never empty when sent), oldest first.
    pub ids: Vec<NotificationId>,
    /// What each of them now carries as `settled`.
    pub settled: NotificationSettled,
    /// Unread `needs-you` entries whose card still waits, of every workspace.
    pub needs_you: u32,
}

/// The counts the bell's badge shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NotificationCounts {
    /// Unread entries.
    pub unread: u32,
    /// Unread `needs-you` entries whose card has not settled.
    pub needs_you: u32,
}

/// What a settled `card` leaves on its entries; `None` while it is pending or waits for nobody.
/// It settled when the card says, else `now`: the card is being settled as this is called, and
/// its creation may be hours earlier.
pub fn settled_of(card: &Card, now: Timestamp) -> Option<NotificationSettled> {
    let status = card.status.filter(|s| *s != CardStatus::Pending)?;
    let at = card.settled_at.unwrap_or(now);
    let words = match &card.outcome {
        Some(CardOutcome::Question(q)) => q
            .answers
            .iter()
            .filter(|a| !a.dismissed)
            .filter_map(|a| {
                let mut parts: Vec<&str> = a.selected.iter().map(String::as_str).collect();
                parts.extend(a.other.as_deref().map(str::trim).filter(|o| !o.is_empty()));
                (!parts.is_empty()).then(|| parts.join(", "))
            })
            .collect::<Vec<_>>()
            .join("; "),
        Some(CardOutcome::Confirmation(c)) => c.reason.clone().unwrap_or_default(),
        Some(CardOutcome::AddPlugin(a)) if status == CardStatus::Declined => {
            a.reason.clone().unwrap_or_default()
        }
        Some(CardOutcome::LinkMcp(l)) if status == CardStatus::Declined => {
            l.reason.clone().unwrap_or_default()
        }
        _ => String::new(),
    };
    Some(NotificationSettled {
        status,
        at,
        summary: clip(&words, BODY_MAX, true),
    })
}
