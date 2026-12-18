//! What Papote keeps of a connected account outside the secret store (design: Connected
//! accounts › 6): its row, which Settings lists even while the store is locked, and the
//! person's own client of a provider. Neither ever holds a token or a client secret.

use super::id::{AccountKey, ProviderId};
use crate::ids::AccountId;
use crate::oauth::ClientRef;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// A connected account. One per `(provider, subject)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Account {
    /// Its opaque id: the key of its tokens in the secret store.
    pub id: AccountId,
    /// The provider it is an account of.
    pub provider: ProviderId,
    /// What a grant names (`account:<provider>/<key>`); never changes.
    pub key: AccountKey,
    /// What the person reads: the email as last seen, else the name, else the key.
    pub label: String,
    /// The provider's user id: a reconnect must sign in as the same subject.
    pub subject: String,
    /// The scopes granted, as the provider wrote them back.
    pub scopes: Vec<String>,
    /// Scopes asked and not given, for the next reconnect.
    pub scopes_wanted: Vec<String>,
    /// As last known; *expires soon* is worked out when read ([`super::AccountService`]).
    pub status: AccountStatus,
    /// Why the status is what it is, in words for the person; `None` when ready.
    pub status_words: Option<String>,
    /// When the access token expires, when the provider said.
    pub expires_at: Option<Timestamp>,
    /// When the account was first connected.
    pub connected_at: Timestamp,
    /// When its tokens were last got or renewed.
    pub refreshed_at: Option<Timestamp>,
    /// Whose client the tokens were issued to.
    pub client: ClientRef,
}

impl Account {
    /// The target of the permission item that grants it: `<provider>/<key>`.
    pub fn target(&self) -> String {
        format!("{}/{}", self.provider, self.key)
    }
}

/// An account's status, as Settings shows it and a plugin is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AccountStatus {
    /// Its token can be got.
    Ready,
    /// The provider refused a renewal, the token expired with nothing to renew it, or the
    /// client it used is gone: the person reconnects.
    NeedsSignIn,
    /// Ready, without some scopes asked (the person unticked them at the provider).
    MissingScopes,
    /// A token that cannot be renewed expires within [`super::catalogue::EXPIRES_SOON_DAYS`].
    ExpiresSoon,
    /// A sign-in is waiting for the browser.
    Connecting,
}

impl AccountStatus {
    /// The text kept in the row's indexed column and on the wire (`needsSignIn`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::NeedsSignIn => "needsSignIn",
            Self::MissingScopes => "missingScopes",
            Self::ExpiresSoon => "expiresSoon",
            Self::Connecting => "connecting",
        }
    }

    /// The status of [`AccountStatus::as_str`]; `None` for another text.
    pub fn parse(text: &str) -> Option<Self> {
        [
            Self::Ready,
            Self::NeedsSignIn,
            Self::MissingScopes,
            Self::ExpiresSoon,
            Self::Connecting,
        ]
        .into_iter()
        .find(|s| s.as_str() == text)
    }
}

/// The person's own client for a provider (Settings › Connected accounts › Advanced), which
/// takes precedence over Papote's. A client id is not secret; its secret, when the provider
/// needs one, is in the secret store (`secret:account/<provider>.client-secret`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnClient {
    /// The provider.
    pub provider: ProviderId,
    /// The client id the person entered.
    pub client_id: String,
    /// Whether a client secret was saved with it.
    pub has_secret: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_status_reads_back_from_its_text() {
        for s in [
            AccountStatus::Ready,
            AccountStatus::NeedsSignIn,
            AccountStatus::MissingScopes,
            AccountStatus::ExpiresSoon,
            AccountStatus::Connecting,
        ] {
            assert_eq!(AccountStatus::parse(s.as_str()), Some(s));
            let json = serde_json::to_string(&s).unwrap();
            assert_eq!(json, format!("\"{}\"", s.as_str()));
        }
        assert_eq!(AccountStatus::parse("locked"), None);
    }
}
