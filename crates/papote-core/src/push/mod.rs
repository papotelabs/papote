//! Web Push to a browser of a remote backend: the person is alerted with their phone locked
//! or Papote closed. The server keeps one [`PushSubscription`] per browser that asked (at most
//! [`MAX_SUBSCRIPTIONS`]), with the person's [`PushPrefs`] for it, and sends each new bell entry
//! those preferences let through to the browser's push service, encrypted for that browser
//! alone (RFC 8291). The rules mirror what the shell does with a desktop notification
//! (`reactionTo` in `shell/src/state/notificationRules.ts`); the words and the route are made by
//! the browser's service worker with the shell's own functions, never here.
//!
//! An endpoint and its two keys are secrets: whoever holds them can send to the browser. They
//! are never logged, never in a `Debug`, an error or an export.

mod store;

pub use store::PushStore;

use crate::ids::{PushSubscriptionId, WorkspaceSlug};
use crate::notification::NotificationKind;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use ts_rs::TS;

/// Most subscriptions kept: past it, saving a new one drops the one longest unused, in the
/// same transaction.
pub const MAX_SUBSCRIPTIONS: u32 = 16;

/// Most workspaces a [`PushPrefs`] names.
pub const MAX_PREF_WORKSPACES: usize = 256;

/// Longest IANA time zone name a [`PushPrefs`] holds.
pub const MAX_TIME_ZONE: usize = 64;

/// A workspace's level for push, as Settings › Notifications sets it; a workspace absent from
/// [`PushPrefs::workspaces`] lets everything through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PushWorkspaceLevel {
    /// Only an entry of kind `needs-you`.
    NeedsMe,
    /// Nothing: the bell alone.
    BellOnly,
}

/// What one browser is sent: the person's notification settings as that browser's shell holds
/// them, sent again by the shell whenever they change (`push.updatePrefs`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PushPrefs {
    /// The kinds whose desktop notification is on (the shell's per-kind `desktop` switch); a
    /// kind not listed is never pushed.
    pub kinds: Vec<NotificationKind>,
    /// Whether the push carries the entry's title, body and link; off, only its workspace and
    /// kind (a shared screen).
    pub show_text: bool,
    /// Each workspace's level, by slug; absent is everything.
    #[serde(default)]
    pub workspaces: BTreeMap<WorkspaceSlug, PushWorkspaceLevel>,
    /// Do not disturb until this time; `null`: off.
    #[serde(default)]
    pub dnd_until: Option<Timestamp>,
    /// Do not disturb every night, 22:00 to 08:00 in [`PushPrefs::time_zone`].
    pub nightly: bool,
    /// The browser's IANA time zone (`Europe/Paris`), for the nightly hours.
    pub time_zone: String,
}

/// One browser's subscription as kept. Its `Debug` shows the id alone: the endpoint and the
/// keys are secrets.
#[derive(Clone, PartialEq, Eq)]
pub struct PushSubscription {
    /// The opaque handle the shell keeps.
    pub id: PushSubscriptionId,
    /// The push service's address for this browser (`https://…`), as the browser gave it.
    pub endpoint: String,
    /// The browser's P-256 public key, uncompressed (65 bytes).
    pub p256dh: Vec<u8>,
    /// The browser's authentication secret (16 bytes).
    pub auth: Vec<u8>,
    /// What this browser is sent.
    pub prefs: PushPrefs,
    /// The last time it was saved, its preferences changed or a push reached it: the one
    /// longest unused is dropped past [`MAX_SUBSCRIPTIONS`].
    pub last_used: Timestamp,
}

impl fmt::Debug for PushSubscription {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PushSubscription")
            .field("id", &self.id)
            .field("endpoint", &"‹redacted›")
            .field("keys", &"‹redacted›")
            .field("last_used", &self.last_used)
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_subscription_never_prints_its_endpoint_or_keys() {
        let sub = PushSubscription {
            id: PushSubscriptionId::parse("ps_01JD3X9A2K0000000000000000").unwrap(),
            endpoint: "https://fcm.googleapis.com/fcm/send/abcdef".into(),
            p256dh: vec![4; 65],
            auth: vec![9; 16],
            prefs: PushPrefs {
                kinds: vec![NotificationKind::NeedsYou],
                show_text: true,
                workspaces: BTreeMap::new(),
                dnd_until: None,
                nightly: false,
                time_zone: "UTC".into(),
            },
            last_used: Timestamp(1),
        };
        let shown = format!("{sub:?}");
        assert!(!shown.contains("fcm"));
        assert!(!shown.contains("abcdef"));
        assert!(shown.contains("ps_01JD3X9A2K0000000000000000"));
    }

    #[test]
    fn prefs_read_as_the_shell_sends_them() {
        let prefs: PushPrefs = serde_json::from_value(serde_json::json!({
            "kinds": ["needs-you", "notify"],
            "showText": false,
            "workspaces": { "dev": "needs-me", "ops": "bell-only" },
            "dndUntil": null,
            "nightly": true,
            "timeZone": "Europe/Paris"
        }))
        .unwrap();
        assert_eq!(prefs.workspaces.len(), 2);
        assert!(prefs.nightly);
        let unknown = serde_json::json!({
            "kinds": [], "showText": true, "nightly": false, "timeZone": "UTC", "sound": true
        });
        assert!(serde_json::from_value::<PushPrefs>(unknown).is_err());
        let bad_slug = serde_json::json!({
            "kinds": [], "showText": true, "nightly": false, "timeZone": "UTC",
            "workspaces": { "Not A Slug": "bell-only" }
        });
        assert!(serde_json::from_value::<PushPrefs>(bad_slug).is_err());
    }
}
