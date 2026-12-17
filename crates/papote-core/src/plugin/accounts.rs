//! A plugin's use of the person's connected accounts (design: Connected accounts › 5.4, 5.5).
//!
//! **No token in a component, ever** (decided, design § 10 Q4). A wasm plugin writes the
//! reference `account:<provider>/<key>` where a token would go, in a request header
//! (`Authorization: Bearer account:google/me@gmail.com`), and its runner swaps it for the
//! account's access token at the last moment, only when every rule holds:
//! 1. the request uses TLS, never in clear, not even to loopback, and its host is exactly one
//!    of the provider's API hosts ([`AccountReference::check_host`]), on each hop;
//! 2. the plugin's Granted list in its workspace holds the account (else the runner asks for it,
//!    `grant.ask`, as for a secret);
//! 3. the core answers [`ACCOUNT_TOKEN`] after checking the grant again from the record, and the
//!    runner marks the header sensitive.
//!
//! The account grant implies reaching those API hosts for requests carrying the reference
//! (decided, design § 10 Q7); any other request to them still needs a `network:` item. A `401`
//! is reported as [`ACCOUNT_REJECTED`], with no token, so the core renews before the next use.
//!
//! A native (power) backend runs without a sandbox, so it is answered [`ACCOUNT_TOKEN`] itself,
//! by the rules of `secret.read`: the grant recorded in its workspace, one Activity row per read.
//!
//! Both kinds may send [`ACCOUNT_LIST`] (the accounts granted to the plugin, never the others)
//! and a wasm plugin [`ACCOUNT_ENSURE`] (the card of design § 5.3, during an agent's tool call).
//! The core tells running processes granted an account of its changes, [`ACCOUNT_CHANGED`].
//!
//! A refusal's words end with one code a plugin can test ([`AccountRefusal::code`]), after
//! `; `: `account-not-granted`, `account-missing`, `needs-sign-in`, `missing-scopes: <names>`,
//! `store-locked`, `host-not-allowed`, `unavailable`.

use super::secrets::ACCOUNT_REFERENCE_PREFIX;
use crate::accounts::catalogue::{Provider, provider};
use crate::accounts::{AccessToken, Account, AccountStatus};
use crate::permission_items::{Item, Kind};
use crate::plugin::permissions::HostOs;
use crate::secret_store::SecretText;
use crate::time::Timestamp;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The family's prefix: the requests a plugin's process sends the core about accounts.
pub const ACCOUNT_PREFIX: &str = "account.";

/// A runner's request for the token of an account its component referred to, params
/// [`AccountTokenParams`], result [`AccountTokenAnswer`]; a native backend's request for the
/// token itself. Refused for a component's own call: it gets no token, ever.
pub const ACCOUNT_TOKEN: &str = "account.token";

/// The accounts granted to the plugin in its workspace, params `{}`, result
/// `{ "accounts": [`[`PluginAccount`]`] }`.
pub const ACCOUNT_LIST: &str = "account.list";

/// Asks the person for an account of a provider while the plugin serves an agent's tool call,
/// params [`AccountEnsureParams`], result `{ "account": "<provider>/<key>" }`.
pub const ACCOUNT_ENSURE: &str = "account.ensure";

/// A runner's report that the provider answered `401` to a request that carried the account's
/// token, params [`AccountRejectedParams`]: never the token.
pub const ACCOUNT_REJECTED: &str = "account.rejected";

/// The notification the core sends the running processes granted an account when it changed,
/// params [`AccountChangedParams`]; never a token. A wasm plugin's runner hands it to the
/// component as every core message but `grant.update`.
pub const ACCOUNT_CHANGED: &str = "account.changed";

/// The words a component's own [`ACCOUNT_TOKEN`] is refused with.
pub const NO_TOKEN_FOR_COMPONENT: &str = "a plugin component never holds an account's token: \
     write the reference `account:<provider>/<account>` in the request's Authorization header \
     (`Bearer account:google/me@gmail.com`) and Papote puts the token in";

/// One account a plugin refers to, `account:<provider>/<key>` as a request header or a request
/// names it: a provider of the catalogue and one account of it, never a glob or the request
/// form `account:<provider>`. Lower case, as a grant writes it.
#[derive(Debug, Clone)]
pub struct AccountReference {
    provider: &'static Provider,
    item: Item,
}

impl PartialEq for AccountReference {
    /// By the item: the provider is read from it.
    fn eq(&self, other: &Self) -> bool {
        self.item == other.item
    }
}

impl Eq for AccountReference {}

impl AccountReference {
    /// The reference written `text`: `account:<provider>/<key>` or `<provider>/<key>`.
    ///
    /// # Errors
    /// [`AccountRefusal::Malformed`] when it names no account of a provider Papote has.
    pub fn parse(text: &str) -> Result<Self, AccountRefusal> {
        let target = text.strip_prefix(ACCOUNT_REFERENCE_PREFIX).unwrap_or(text);
        let malformed = || AccountRefusal::Malformed(text.to_owned());
        let item =
            Item::with_kind(Kind::Account, target, HostOs::current()).map_err(|_| malformed())?;
        if item.is_glob() || item.is_account_request() {
            return Err(malformed());
        }
        let provider = item
            .account_parts()
            .and_then(|(p, _)| provider(p))
            .ok_or_else(malformed)?;
        Ok(Self { provider, item })
    }

    /// The catalogue's entry of its provider.
    pub fn provider(&self) -> &'static Provider {
        self.provider
    }

    /// `<provider>/<key>`, as a grant's item names it after `account:`.
    pub fn target(&self) -> &str {
        self.item.target()
    }

    /// The account's key (`me@gmail.com`).
    pub fn key(&self) -> &str {
        self.item
            .account_parts()
            .and_then(|(_, key)| key)
            .unwrap_or_default()
    }

    /// The permission item that grants it, `account:<provider>/<key>`.
    pub fn item(&self) -> &Item {
        &self.item
    }

    /// Whether its token may go to `host`:`port`, over TLS when `tls`: only to exactly one of
    /// the provider's API hosts, on 443, over TLS. Checked before anything is asked or read.
    ///
    /// # Errors
    /// [`AccountRefusal::HostNotAllowed`] saying which rule failed; nothing was sent.
    pub fn check_host(&self, tls: bool, host: &str, port: u16) -> Result<(), AccountRefusal> {
        let refuse = |why: String| AccountRefusal::HostNotAllowed {
            target: self.target().to_owned(),
            why,
        };
        if !tls {
            return Err(refuse(format!(
                "an account is used only over https, never in clear: http://{host}:{port} is \
                 not; nothing was sent"
            )));
        }
        let bare = host.strip_suffix('.').unwrap_or(host);
        if !self.provider.allows_host(bare) || port != 443 {
            return Err(refuse(format!(
                "{host}:{port} is not one of the hosts a {} account is sent to ({}, on 443); \
                 nothing was sent",
                self.provider.name,
                self.provider.api_hosts.join(", ")
            )));
        }
        Ok(())
    }
}

/// Why an account was not used for a plugin. Its words never hold a token; [`Self::sentence`]
/// ends with [`Self::code`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccountRefusal {
    /// Not `account:<provider>/<key>` of a provider Papote has.
    #[error("{0:?} names no connected account (account:<provider>/<account>)")]
    Malformed(String),
    /// The plugin's grant in its workspace does not hold the account, or the person blocked it.
    #[error("the account {0} is not granted to this plugin in this workspace")]
    NotGranted(String),
    /// The account holds scopes the plugin's grant does not cover, from a provider whose one
    /// token carries them all (design § 5.4): the person is asked again, on a new card.
    #[error(
        "the account {target} now holds scopes this plugin's grant does not cover ({}): the \
         person is asked again",
        scopes.join(" ")
    )]
    BeyondGrant {
        /// `<provider>/<key>`.
        target: String,
        /// The account's scopes beyond the grant, as the provider writes them.
        scopes: Vec<String>,
    },
    /// No such account is connected (signed out, or never connected).
    #[error("no account {0} is connected in Papote")]
    Missing(String),
    /// The person must reconnect the account.
    #[error("the account {target} needs the person to sign in again: {words}")]
    NeedsSignIn {
        /// `<provider>/<key>`.
        target: String,
        /// Why, in the service's words.
        words: String,
    },
    /// The account lacks scopes the plugin was granted: the person reconnects it with them.
    #[error("the account {target} lacks scopes the plugin was granted: the person reconnects it")]
    MissingScopes {
        /// `<provider>/<key>`.
        target: String,
        /// The scopes missing, as the grant names them.
        scopes: Vec<String>,
    },
    /// The secret store is locked: the person unlocks it.
    #[error("the secret store is locked; ask the person to unlock it")]
    StoreLocked,
    /// Not a host, scheme or port the account's token may go to.
    #[error("{why}")]
    HostNotAllowed {
        /// `<provider>/<key>`.
        target: String,
        /// Which rule failed.
        why: String,
    },
    /// The provider or the store could not be reached: try later.
    #[error("{0}")]
    Unavailable(String),
}

impl AccountRefusal {
    /// The code a plugin tests (design § 5.5).
    pub fn code(&self) -> String {
        match self {
            Self::NotGranted(_) | Self::BeyondGrant { .. } => "account-not-granted".into(),
            Self::Malformed(_) | Self::Missing(_) => "account-missing".into(),
            Self::NeedsSignIn { .. } => "needs-sign-in".into(),
            Self::MissingScopes { scopes, .. } => format!("missing-scopes: {}", scopes.join(" ")),
            Self::StoreLocked => "store-locked".into(),
            Self::HostNotAllowed { .. } => "host-not-allowed".into(),
            Self::Unavailable(_) => "unavailable".into(),
        }
    }

    /// The words and the code, `<words>; <code>`: what a refusal says, the runner putting
    /// `refused by the Papote sandbox: ` before it.
    pub fn sentence(&self) -> String {
        format!("{self}; {}", self.code())
    }
}

/// The code a refusal's `sentence` ends with ([`AccountRefusal::code`]); `None` for words that
/// end with none.
pub fn refusal_code(sentence: &str) -> Option<&str> {
    let (_, code) = sentence.rsplit_once("; ")?;
    const CODES: [&str; 7] = [
        "account-not-granted",
        "account-missing",
        "needs-sign-in",
        "missing-scopes",
        "store-locked",
        "host-not-allowed",
        "unavailable",
    ];
    CODES
        .iter()
        .any(|c| code == *c || code.starts_with(&format!("{c}: ")))
        .then_some(code)
}

/// The request of `requests` (a manifest's) for an account of `provider`
/// (`account:<provider>`, optional or not): its scopes are what a grant of such an account
/// takes, and its `why` what the card quotes. `None`: the plugin does not ask for one, so no
/// account of that provider is offered to it at run time.
pub fn declared_request<'a>(
    requests: &'a [crate::permission_items::request::Request],
    provider: &str,
) -> Option<&'a crate::permission_items::request::Request> {
    requests
        .iter()
        .find(|r| r.item.account_parts() == Some((provider, None)))
}

/// [`ACCOUNT_TOKEN`]'s params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountTokenParams {
    /// `<provider>/<key>` (or `account:<provider>/<key>`).
    pub account: String,
    /// The host the runner sends the token to, checked again by the core; absent for a native
    /// backend, which is trusted with the token itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub host: Option<String>,
}

/// [`ACCOUNT_TOKEN`]'s answer. `Debug` never prints the token.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountTokenAnswer {
    /// The access token, sent as `Authorization: Bearer <token>`.
    pub token: String,
    /// When it expires, when the provider said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
}

impl std::fmt::Debug for AccountTokenAnswer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AccountTokenAnswer")
            .field("token", &"<hidden>")
            .field("expires_at", &self.expires_at)
            .finish()
    }
}

impl From<&AccessToken> for AccountTokenAnswer {
    fn from(token: &AccessToken) -> Self {
        Self {
            token: token.value.expose().to_owned(),
            expires_at: token.expires_at,
        }
    }
}

/// [`ACCOUNT_REJECTED`]'s params: which account; never the token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountRejectedParams {
    /// `<provider>/<key>`.
    pub account: String,
}

/// [`ACCOUNT_ENSURE`]'s params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct AccountEnsureParams {
    /// The provider (`google`), which the manifest must request (`account:google`).
    pub provider: String,
    /// The scopes the plugin needs now: among those its manifest declares for the provider. The
    /// grant takes all the declared ones (all or nothing, design § 10 Q3).
    #[serde(default)]
    pub scopes: Vec<String>,
    /// The account's key, when the plugin knows which one; otherwise the provider's one
    /// connected account.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

/// An account's status as a plugin is told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum PluginAccountStatus {
    /// Its token can be got.
    Ready,
    /// The person must sign in again.
    NeedsSignIn,
    /// Ready, without some scopes the person was asked for.
    MissingScopes,
    /// A token that cannot be renewed expires soon.
    ExpiresSoon,
    /// A sign-in is waiting for the browser.
    Connecting,
    /// Signed out: the account is gone.
    Missing,
}

impl From<Option<AccountStatus>> for PluginAccountStatus {
    fn from(status: Option<AccountStatus>) -> Self {
        match status {
            Some(AccountStatus::Ready) => Self::Ready,
            Some(AccountStatus::NeedsSignIn) => Self::NeedsSignIn,
            Some(AccountStatus::MissingScopes) => Self::MissingScopes,
            Some(AccountStatus::ExpiresSoon) => Self::ExpiresSoon,
            Some(AccountStatus::Connecting) => Self::Connecting,
            None => Self::Missing,
        }
    }
}

/// One account of [`ACCOUNT_LIST`]: granted to the plugin in its workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PluginAccount {
    /// `<provider>/<key>`: what a header refers to after `account:`.
    pub account: String,
    /// The provider (`google`).
    pub provider: String,
    /// What the person reads (the email as last seen).
    pub label: String,
    /// The scopes granted to the plugin with it.
    pub scopes: Vec<String>,
    /// Its status now.
    pub status: PluginAccountStatus,
}

/// [`ACCOUNT_CHANGED`]'s params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountChangedParams {
    /// `<provider>/<key>`.
    pub account: String,
    /// Its status now; `missing` once signed out.
    pub status: PluginAccountStatus,
}

/// Where the plugin host reads the person's accounts and their tokens: the core's
/// [`crate::accounts::AccountService`] (its implementation is in `accounts/plugin_source.rs`);
/// [`NoAccounts`] where there is none. The host checks the plugin's grant first: this answers
/// for an account the grant names.
#[async_trait]
pub trait PluginAccountSource: Send + Sync {
    /// Whether plugins may reach accounts at all now: the host answers every `account.*`
    /// request with this refusal first (the server's: `unavailable` while the experimental
    /// `connectedAccounts` is off).
    async fn available(&self) -> Result<(), AccountRefusal> {
        Ok(())
    }

    /// Every connected account, its status as of now. No token.
    async fn accounts(&self) -> Result<Vec<Account>, AccountRefusal>;

    /// The token of `account` for a plugin granted it with `scopes` (as the grant names them),
    /// never wider than them: refused when the account lacks one of them, holds more from a
    /// provider that cannot narrow a token ([`AccountRefusal::BeyondGrant`]), or cannot give a
    /// token now.
    async fn token(
        &self,
        account: &AccountReference,
        scopes: &[String],
    ) -> Result<AccessToken, AccountRefusal>;

    /// The provider answered `401` to a request that carried `sent`: the next token is renewed.
    async fn rejected(&self, account: &AccountReference, sent: &SecretText);
}

/// No accounts: every token is refused as missing. A host in tests, and before the server binds
/// its service.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAccounts;

#[async_trait]
impl PluginAccountSource for NoAccounts {
    async fn accounts(&self) -> Result<Vec<Account>, AccountRefusal> {
        Ok(Vec::new())
    }

    async fn token(
        &self,
        account: &AccountReference,
        _scopes: &[String],
    ) -> Result<AccessToken, AccountRefusal> {
        Err(AccountRefusal::Missing(account.target().to_owned()))
    }

    async fn rejected(&self, _account: &AccountReference, _sent: &SecretText) {}
}

#[cfg(test)]
#[path = "accounts_tests.rs"]
mod tests;
