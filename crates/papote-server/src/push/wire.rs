//! The `push.*` methods' params and results, their errors' `data`, and the payload a push
//! carries to the service worker: generated into `bindings/` (ts-rs), so the shell, its service
//! worker and the server agree.
//!
//! - `push.status` `{}` → [`PushStatus`].
//! - `push.subscribe` [`PushSubscribeParams`] → [`PushSubscribeResult`].
//! - `push.updatePrefs` [`PushUpdatePrefsParams`] → [`PushUpdatePrefsResult`].
//! - `push.unsubscribe` [`PushIdParams`] → [`PushUnsubscribeResult`].
//! - `push.test` [`PushIdParams`] → [`PushTestResult`].
//! - `push.front` [`PushFrontParams`] → `{}`.
//!
//! Errors: `-32002` with [`PushRefusalData`] when push is unavailable (every method but
//! `push.status`, which says it in its answer) or the session ended during a subscribe;
//! `-32602` with [`PushRefusalData`] for an endpoint refused (`unknown-push-service` names its
//! host), and without data for other params that do not read or are out of bounds.

use papote_core::ids::{ConversationId, NotificationId, PushSubscriptionId, WorkspaceSlug};
use papote_core::notification::NotificationKind;
use papote_core::push::PushPrefs;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The payload version this server writes ([`PushPayload::v`]).
pub const PAYLOAD_VERSION: u32 = 1;

/// Why push is unavailable or a request refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PushRefusal {
    /// This server is the desktop app's local sidecar, not a remote backend.
    NotRemote,
    /// The remote backend's public origin is not `https` (nor on this machine).
    NoHttpsOrigin,
    /// The secret store, which keeps the server's signing key, is locked.
    SecretStoreLocked,
    /// The secret store cannot be read or written now: no key is made in its stead.
    SecretStoreUnavailable,
    /// The subscriptions could not be read at start.
    StoreUnavailable,
    /// The browser's push service is not one Papote knows (`host` names it).
    UnknownPushService,
    /// The endpoint is not one Papote sends to (scheme, port, user, address, length).
    BadEndpoint,
    /// The browser's keys are not valid.
    BadKeys,
    /// The session of the connection ended during the request.
    SessionEnded,
}

/// `data` of a `push.*` error.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushRefusalData {
    /// Why.
    pub reason: PushRefusal,
    /// The push service's host, for `unknown-push-service`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub host: Option<String>,
}

/// `push.status` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushStatus {
    /// Whether the browser may subscribe.
    pub available: bool,
    /// Why not, when not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<PushRefusal>,
    /// The server's VAPID public key (base64url, the uncompressed point): the browser's
    /// `applicationServerKey`. Present when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub public_key: Option<String>,
}

/// `push.subscribe` params: the browser's `PushSubscription` and its preferences. Saving the
/// same endpoint again replaces its row (and its id); `previous` names the subscription this
/// browser had, whose row goes when its endpoint changed. No `Debug`: the endpoint and the
/// keys are secrets.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PushSubscribeParams {
    /// The push service's address for this browser (`subscription.endpoint`).
    pub endpoint: String,
    /// `subscription.getKey("p256dh")` in base64url: 65 bytes, a P-256 point.
    pub p256dh: String,
    /// `subscription.getKey("auth")` in base64url: 16 bytes.
    pub auth: String,
    /// What this browser is sent.
    pub prefs: PushPrefs,
    /// The id this browser held before, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub previous: Option<PushSubscriptionId>,
}

/// `push.subscribe` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushSubscribeResult {
    /// The subscription's opaque id, for the other methods: kept by the shell.
    pub id: PushSubscriptionId,
}

/// `push.updatePrefs` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PushUpdatePrefsParams {
    /// The subscription.
    pub id: PushSubscriptionId,
    /// Its new preferences.
    pub prefs: PushPrefs,
}

/// `push.updatePrefs` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushUpdatePrefsResult {
    /// Whether the id is still kept: `false`, the shell subscribes again.
    pub known: bool,
}

/// `push.unsubscribe` and `push.test` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PushIdParams {
    /// The subscription.
    pub id: PushSubscriptionId,
}

/// `push.unsubscribe` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushUnsubscribeResult {
    /// Whether it was kept.
    pub removed: bool,
}

/// What a push came to, as the settings page words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum PushOutcome {
    /// The push service took it (it reaches the browser when the device is reachable).
    Delivered,
    /// The subscription is gone (expired, or the browser unsubscribed, or no longer kept
    /// here): subscribe again.
    Gone,
    /// The push service refused it (or answered a redirect, which is not followed).
    Refused,
    /// The push service could not be reached, or kept failing.
    Unreachable,
    /// A test of this subscription was sent moments ago: try again shortly.
    TooSoon,
}

/// `push.test` result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushTestResult {
    /// What the test push came to.
    pub outcome: PushOutcome,
}

/// `push.front` params: whether this connection's device has Papote in front. Repeated about
/// every 30 s while it is (a lease that lapses after 75 s); `front: false` ends it at once, and
/// so does the connection's close.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct PushFrontParams {
    /// The subscription of this device.
    pub id: PushSubscriptionId,
    /// Whether Papote is in front on it.
    pub front: bool,
}

/// What a push carries, JSON, encrypted for the browser alone and padded to a fixed size. The
/// service worker makes the words and the route from it with the shell's own functions
/// (`desktopText`, `entryHref`). Without `showText`, `title`, `body` and `link` are absent.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PushPayload {
    /// Its format's version: 1.
    pub v: u32,
    /// A test push of the settings page (`push.test`): it names no entry.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub test: bool,
    /// The bell entry's id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub id: Option<NotificationId>,
    /// What raised it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub kind: Option<NotificationKind>,
    /// Its workspace's slug.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
    /// Its workspace's display name (cut to 64 characters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace_name: Option<String>,
    /// The conversation it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub conversation: Option<ConversationId>,
    /// The entry's title, cut to 140 characters on one line: only with `showText`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub title: Option<String>,
    /// Its body, cut likewise: only with `showText`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub body: Option<String>,
    /// A plugin's `notify` button's link (an in-app route or a `show:` link), as `entryLink`
    /// reads it: only with `showText`, and only for a `notify` of a workspace about no
    /// conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub link: Option<String>,
}
