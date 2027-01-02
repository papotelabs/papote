//! The wire types of `phone.pairing`, `phone.enable`, `phone.disable` and `phone.changed`
//! ([`crate::phone::methods`]).

use papote_core::ids::WorkspaceSlug;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `phone.changed`: the phone listener was started or stopped. It goes to every window, a phone's
/// included, so it carries no address and no key: the desktop app asks `phone.pairing` again.
pub const PHONE_CHANGED: &str = "phone.changed";

/// How the phone reaches this backend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "lowercase")]
#[ts(export)]
pub enum PhoneMode {
    /// The local sidecar starts a second listener on the LAN, with a self-signed certificate.
    Lan,
    /// The server is already a remote backend: its own origin and access key are used.
    Remote,
}

/// `phone.pairing`, `phone.enable` and `phone.disable` params. Refused `-32002` when the plugin
/// is not added to the workspace or its recorded grant does not hold `pairing`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct PhoneParams {
    /// The workspace the plugin is added to.
    pub workspace: WorkspaceSlug,
    /// The plugin's id.
    pub plugin: String,
}

/// What a phone needs to connect, and whether it can. Its `url` holds the access key: the
/// `Debug` text hides it.
#[derive(Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PhonePairing {
    /// Whether pairing is possible now; `reason` says why not.
    pub available: bool,
    /// Why it is not available: the flag is off, no address or no shell to serve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reason: Option<String>,
    /// `lan`: the sidecar's own LAN listener; `remote`: the server's public origin.
    pub mode: PhoneMode,
    /// Whether the phone can connect now: always true in `remote` mode, the LAN listener
    /// running in `lan` mode.
    pub enabled: bool,
    /// The address for the QR code, `<origin>/#key=<access key>`; only when `enabled`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub url: Option<String>,
    /// SHA-256 of the certificate, uppercase hex pairs separated by colons (`lan` mode, when
    /// enabled): what the phone's browser shows for the certificate to accept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub fingerprint: Option<String>,
    /// The IPv4 addresses the certificate names (`lan` mode, when enabled); the first is the
    /// one in `url`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub addresses: Option<Vec<String>>,
}

impl std::fmt::Debug for PhonePairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PhonePairing")
            .field("available", &self.available)
            .field("reason", &self.reason)
            .field("mode", &self.mode)
            .field("enabled", &self.enabled)
            .field("url", &self.url.as_ref().map(|_| "[hidden]"))
            .field("fingerprint", &self.fingerprint)
            .field("addresses", &self.addresses)
            .finish()
    }
}

impl PhonePairing {
    /// Not possible now, for `reason`.
    pub fn unavailable(mode: PhoneMode, reason: impl Into<String>) -> Self {
        Self {
            available: false,
            reason: Some(reason.into()),
            mode,
            enabled: false,
            url: None,
            fingerprint: None,
            addresses: None,
        }
    }

    /// Possible, and the LAN listener is not running.
    pub fn idle(mode: PhoneMode) -> Self {
        Self {
            available: true,
            reason: None,
            mode,
            enabled: false,
            url: None,
            fingerprint: None,
            addresses: None,
        }
    }
}

/// `phone.changed` params.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct PhoneChanged {
    /// Whether the phone can connect now.
    pub enabled: bool,
}
