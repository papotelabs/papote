//! The ports of the connected accounts (design: Connected accounts › 3, 6): [`AccountStore`],
//! the rows (SQLite, `papote-store-sqlite`); [`AccountSecrets`], the tokens and client secrets
//! (the secret store, under the owner `account`); [`AccountOAuth`], the provider's endpoints
//! over the network (`papote-accounts`); and [`AccountGrants`], the plugins' grants of an
//! account in every workspace. All are faked in tests ([`super::fake`]).

use super::catalogue::Provider;
use super::id::{AccountKey, AccountSecret, ProviderId};
use super::record::{Account, AccountStatus, OwnClient};
use crate::ids::{AccountId, WorkspaceSlug};
use crate::oauth::{ClientRef, OAuthTokens};
use crate::plugin::names::PluginId;
use crate::secret_store::{MaybeSaved, SecretStoreError, SecretText};
use crate::time::Timestamp;
use async_trait::async_trait;
use std::sync::Arc;

/// Why an account could not be connected, read or signed out. Its words are for the person and
/// never hold a token, a code or a client secret.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AccountError {
    /// The secret store is locked: tokens cannot be read or saved. The store's own words, so the
    /// shell offers its usual unlock.
    #[error("{}", SecretStoreError::Locked)]
    Locked,
    /// Connecting needs the person's own client (Papote ships none for this provider yet, or
    /// the provider needs its secret too), in words that say where to enter it.
    #[error("{0}")]
    NeedsOwnClient(String),
    /// No such provider in the catalogue.
    #[error("Papote has no provider {0:?}")]
    UnknownProvider(String),
    /// No account of this id: signed out, or never connected.
    #[error("no connected account {0}")]
    NotFound(AccountId),
    /// A reconnect signed in as someone else in the browser: nothing was saved.
    #[error("{0}")]
    WrongAccount(String),
    /// The provider refused a renewal or the token expired: the person reconnects.
    #[error("{0}")]
    NeedsSignIn(String),
    /// The provider could not be reached and the token cannot be used meanwhile: try later.
    #[error("{0}")]
    Unavailable(String),
    /// A sign-in or a call failed, in words for the person.
    #[error("{0}")]
    Failed(String),
    /// A value the person gave is refused, in words that never quote a secret.
    #[error("{0}")]
    Invalid(String),
    /// The rows' store failed.
    #[error("store: {0}")]
    Store(String),
    /// The secret store **saved** the change, but it may not survive a power cut
    /// ([`SecretStoreError::NotDurable`]), in the store's own words. Unlike every other variant,
    /// it never means "nothing changed": a flow goes on to its end as after a success, then tells
    /// it ([`AccountError::was_saved`]).
    #[error("{0}")]
    NotDurable(String),
}

impl AccountError {
    /// Whether the change this error answers was saved all the same
    /// ([`AccountError::NotDurable`]).
    pub fn was_saved(&self) -> bool {
        matches!(self, Self::NotDurable(_))
    }

    /// The code a plugin's refusal ends with (design § 5.5), for the errors a plugin can meet.
    pub fn plugin_code(&self) -> Option<&'static str> {
        Some(match self {
            Self::NotFound(_) => "account-missing",
            Self::NeedsSignIn(_) => "needs-sign-in",
            Self::Locked => "store-locked",
            Self::Unavailable(_) => "unavailable",
            _ => return None,
        })
    }
}

impl From<SecretStoreError> for AccountError {
    fn from(e: SecretStoreError) -> Self {
        match e {
            SecretStoreError::Locked => Self::Locked,
            e @ SecretStoreError::NotDurable(_) => Self::NotDurable(e.to_string()),
            other => Self::Store(other.to_string()),
        }
    }
}

impl MaybeSaved for AccountError {
    fn was_saved(&self) -> bool {
        AccountError::was_saved(self)
    }
}

/// The accounts' rows and the person's own clients, app-wide. Never a token or a secret.
#[async_trait]
pub trait AccountStore: Send + Sync {
    /// Every account, by provider then key.
    async fn accounts(&self) -> Result<Vec<Account>, AccountError>;

    /// One account; `None` when there is none of this id.
    async fn account(&self, id: &AccountId) -> Result<Option<Account>, AccountError>;

    /// Saves `account`, replacing the one of the same id. Two accounts of one provider never
    /// share a key or a subject: the store refuses it.
    async fn put_account(&self, account: &Account) -> Result<(), AccountError>;

    /// Removes the account's row. Removing one that is not there is no error.
    async fn remove_account(&self, id: &AccountId) -> Result<(), AccountError>;

    /// The person's own clients, by provider.
    async fn own_clients(&self) -> Result<Vec<OwnClient>, AccountError>;

    /// Saves the person's own client of its provider, replacing one before.
    async fn put_own_client(&self, client: &OwnClient) -> Result<(), AccountError>;

    /// Forgets the person's own client of `provider`. None there is no error.
    async fn remove_own_client(&self, provider: &ProviderId) -> Result<(), AccountError>;
}

/// The accounts' secrets in the secret store, under the owner `account`. Every method answers
/// [`AccountError::Locked`] while the store is locked, never "not set".
#[async_trait]
pub trait AccountSecrets: Send + Sync {
    /// The value of `secret`; `None` when not set.
    async fn get(&self, secret: &AccountSecret) -> Result<Option<SecretText>, AccountError>;

    /// Sets `secret` to `value`, or clears it with `None`.
    async fn put(
        &self,
        secret: &AccountSecret,
        value: Option<&SecretText>,
    ) -> Result<(), AccountError>;

    /// Whether the store is locked now: a sign-in is refused at once then (its tokens could not
    /// be saved).
    async fn is_locked(&self) -> bool;
}

/// Every workspace's grants, held for one removal ([`AccountGrants::reserve`]): nothing else
/// changes them until it is dropped.
pub struct GrantsReservation {
    workspaces: Vec<WorkspaceSlug>,
    _held: Box<dyn Send + Sync>,
}

impl GrantsReservation {
    /// A reservation of `workspaces`, kept by `held` until the reservation is dropped.
    pub fn new(workspaces: Vec<WorkspaceSlug>, held: impl Send + Sync + 'static) -> Self {
        Self {
            workspaces,
            _held: Box::new(held),
        }
    }

    /// The workspaces it holds.
    pub fn workspaces(&self) -> &[WorkspaceSlug] {
        &self.workspaces
    }
}

/// The plugins' grants of accounts, in every workspace's record.
#[async_trait]
pub trait AccountGrants: Send + Sync {
    /// Holds every workspace's grants, so a removal that follows ([`remove_reserved`]) cannot
    /// meet a workspace busy halfway. Fails, with nothing held, when one stays busy: the
    /// caller then has revoked nothing yet.
    ///
    /// [`remove_reserved`]: AccountGrants::remove_reserved
    async fn reserve(&self) -> Result<GrantsReservation, AccountError>;

    /// [`AccountGrants::remove_all`] in the workspaces `reservation` holds.
    async fn remove_reserved(
        &self,
        provider: &ProviderId,
        key: &AccountKey,
        reservation: &GrantsReservation,
    ) -> Result<usize, AccountError>;

    /// Removes every grant of the account `<provider>/<key>` in every workspace, so a
    /// reconnect asks again (decided, design § 10 Q6). How many were removed.
    async fn remove_all(
        &self,
        provider: &ProviderId,
        key: &AccountKey,
    ) -> Result<usize, AccountError>;

    /// Removes `plugin`'s grant of the account `<provider>/<key>` in `workspace` (Settings ›
    /// Connected accounts › **Used by**): the host is told and the removal logged, as for
    /// [`AccountGrants::remove_all`]. `false` when the plugin held no such grant there;
    /// [`AccountError::Invalid`] for a workspace that does not exist.
    async fn remove_one(
        &self,
        workspace: &WorkspaceSlug,
        plugin: &PluginId,
        provider: &ProviderId,
        key: &AccountKey,
    ) -> Result<bool, AccountError>;
}

/// The client a sign-in uses. `Debug` never prints the secret ([`SecretText`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientCredentials {
    /// The client id.
    pub id: String,
    /// The client secret, for a provider whose token endpoint wants one.
    pub secret: Option<SecretText>,
    /// Whose client it is.
    pub which: ClientRef,
}

/// What a sign-in asks the provider, worked out by the core ([`super::AccountService`]).
#[derive(Debug, Clone)]
pub struct ConnectPlan {
    /// The provider.
    pub provider: &'static Provider,
    /// The client.
    pub client: ClientCredentials,
    /// The loopback listener's address.
    pub redirect_uri: String,
    /// The scopes' values: the base ones, those asked, and those the account has.
    pub scopes: Vec<String>,
    /// The authorize parameters beyond the standard ones (`access_type`, `login_hint`, …).
    pub extra: Vec<(String, String)>,
}

/// Who signed in, as the provider's identity endpoint said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AccountIdentity {
    /// The provider's user id.
    pub subject: String,
    /// The email, when given.
    pub email: Option<String>,
    /// Whether the provider says the email is verified.
    pub email_verified: bool,
    /// The person's name, when given.
    pub name: Option<String>,
}

/// A sign-in that came back: the tokens and who they are for. `Debug` never prints a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Connected {
    /// The tokens, with the client's authentication recorded.
    pub tokens: OAuthTokens,
    /// Who signed in.
    pub identity: AccountIdentity,
}

/// One sign-in begun at a provider, waiting for the browser's callback.
#[async_trait]
pub trait ConnectSession: Send + Sync {
    /// The address the browser opens.
    fn address(&self) -> &str;

    /// The `state` this sign-in sent, which the callback must bring back: given to the
    /// loopback listener ([`crate::oauth::ports::SignInRedirect::expect_state`]). `None`: not
    /// known, the listener then takes any callback that carries one.
    fn state(&self) -> Option<&str> {
        None
    }

    /// The callback's `query`, checked (state, then `iss` when promised, then `error`), its code
    /// exchanged, then the identity asked with the token just received. The words of an error
    /// never quote the code, the state or a token.
    async fn finish(&self, query: &str, now: Timestamp) -> Result<Connected, AccountError>;
}

/// The provider's endpoints over the network.
#[async_trait]
pub trait AccountOAuth: Send + Sync {
    /// Begins a sign-in of `plan`: PKCE and a new state. No request is made yet.
    fn begin(&self, plan: ConnectPlan) -> Result<Box<dyn ConnectSession>, AccountError>;

    /// Renews `tokens` at `now`, with `client_secret` when the sign-in sent one. A rotated
    /// refresh token is in the answer. [`AccountError::NeedsSignIn`] when the provider refused
    /// (`invalid_grant`), [`AccountError::Unavailable`] when it could not be asked.
    async fn refresh(
        &self,
        provider: &'static Provider,
        tokens: &OAuthTokens,
        client_secret: Option<&SecretText>,
        now: Timestamp,
    ) -> Result<OAuthTokens, AccountError>;

    /// Renews `tokens` asking only `scopes` (values, a subset of the account's: RFC 6749 § 6),
    /// so the access token answered carries those alone (design § 5.4); its `scopes` are the
    /// reply's, else those asked. A rotated refresh token is in the answer, and stands for the
    /// whole account. Errors as [`AccountOAuth::refresh`].
    async fn narrow(
        &self,
        provider: &'static Provider,
        tokens: &OAuthTokens,
        client_secret: Option<&SecretText>,
        scopes: &[String],
        now: Timestamp,
    ) -> Result<OAuthTokens, AccountError>;

    /// Withdraws the grant of `tokens` at the provider, as its catalogue entry says. An error
    /// is in words for the person; the caller removes the account all the same.
    async fn revoke(
        &self,
        provider: &'static Provider,
        tokens: &OAuthTokens,
    ) -> Result<(), AccountError>;
}

/// What changed, for the topic `accounts` and the processes of plugins granted the account
/// (`account.changed`). The server wires it (design § 7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountNews {
    /// An account's row changed; `status` `None` once it is gone.
    Changed {
        /// The account.
        account: AccountId,
        /// What a grant names it, `<provider>/<key>`.
        target: String,
        /// Its status now.
        status: Option<AccountStatus>,
    },
    /// A sign-out is removing the account: sent before its grants go, so the processes granted
    /// it can still be found and told (`account.changed`, `missing`). [`AccountNews::Changed`]
    /// follows once the row is gone; a sign-out that fails meanwhile leaves the account.
    SigningOut {
        /// The account.
        account: AccountId,
        /// What a grant names it, `<provider>/<key>`.
        target: String,
    },
    /// A sign-in of `provider` ended, however it ended ([`super::ConnectDesk::last_outcome`]).
    ConnectEnded {
        /// The provider.
        provider: ProviderId,
    },
    /// A provider's own client changed.
    ClientChanged {
        /// The provider.
        provider: ProviderId,
    },
}

/// Hears [`AccountNews`].
pub type NewsHook = Arc<dyn Fn(AccountNews) + Send + Sync>;
