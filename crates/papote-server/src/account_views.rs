//! The connected accounts as Settings › Connected accounts and the topic `accounts` show them
//! (design: Connected accounts › 7): each provider with the person's own client (its id, never
//! its secret) and how its last sign-in ended, and each account with its status and the
//! plugins granted it. Nothing here ever holds a token, a code or a client secret: the rows and
//! the catalogue are all they are made of.

use papote_core::accounts::catalogue::ScopeInfo;
use papote_core::accounts::connect::ConnectResult;
use papote_core::accounts::{
    Account, AccountError, AccountKey, AccountStatus, ProviderId, ProviderState,
};
use papote_core::ids::{AccountId, WorkspaceSlug};
use papote_core::oauth::{ClientAuth, ClientRef};
use papote_core::permission_items::Size;
use papote_core::plugin::names::PluginId;
use papote_core::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The topic `accounts` and `accounts.list`: every provider of the catalogue, then every
/// account by provider then key. A change sets `["providers"]` and `["accounts"]` whole.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct AccountsSnapshot {
    /// The providers, in the order Settings lists them.
    pub providers: Vec<ProviderView>,
    /// The accounts.
    pub accounts: Vec<AccountView>,
}

/// One provider in Settings.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ProviderView {
    /// `google`, `microsoft`, `meta`.
    pub id: ProviderId,
    /// The name shown.
    pub name: String,
    /// Whether the person entered their own client, which takes precedence over Papote's.
    pub own_client: bool,
    /// The person's own client id (not secret); `null` without one.
    pub client_id: Option<String>,
    /// Whether a client secret is saved with it. Never the secret.
    pub client_secret_set: bool,
    /// Whether the provider's token endpoint wants a client secret: the Advanced fold asks
    /// for one.
    pub needs_client_secret: bool,
    /// Whether **Connect** needs the person's own client first (Papote ships none for this
    /// provider yet, or the secret is missing).
    pub needs_own_client: bool,
    /// Why, in words that say what to enter where; `null` when it can connect.
    pub words: Option<String>,
    /// Whether a sign-in is waiting for the browser.
    pub connecting: bool,
    /// How the last sign-in ended, until the next starts; `null` when none ended since the
    /// server started.
    pub last_connect: Option<ConnectEnd>,
    /// The scopes a plugin may ask by short name, with the card's words.
    pub scopes: Vec<ScopeView>,
}

/// A scope of the catalogue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ScopeView {
    /// The name a manifest writes: `gmail.readonly`.
    pub short: String,
    /// The value sent to the provider.
    pub value: String,
    /// What it lets a plugin do: `read your email`.
    pub words: String,
    /// Its risk size.
    pub size: Size,
}

/// One connected account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountView {
    /// Its opaque id, which the methods take.
    pub id: AccountId,
    /// Its provider.
    pub provider: ProviderId,
    /// What a grant names (`account:<provider>/<key>`); never changes.
    pub key: AccountKey,
    /// The email as last seen, else the name, else the key.
    pub label: String,
    /// The scopes granted, as the provider wrote them back.
    pub scopes: Vec<String>,
    /// Scopes asked and not given.
    pub scopes_wanted: Vec<String>,
    /// As of now; `connecting` while its **Reconnect** waits for the browser.
    pub status: AccountStatus,
    /// Why the status is what it is; `null` when ready.
    pub words: Option<String>,
    /// When the access token expires, when the provider said.
    pub expires_at: Option<Timestamp>,
    /// When it was first connected.
    pub connected_at: Timestamp,
    /// When its tokens were last got or renewed.
    pub refreshed_at: Option<Timestamp>,
    /// Whether it was connected with the person's own client rather than Papote's.
    pub own_client: bool,
    /// The plugins granted it, per workspace (**Used by**).
    pub used_by: Vec<AccountUse>,
}

/// A plugin granted an account in a workspace, with the scopes granted. The names are as read
/// when the snapshot was made; the ids are what `accounts.revokeGrant` takes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountUse {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The workspace's display name.
    pub workspace_name: String,
    /// The plugin.
    pub plugin: PluginId,
    /// The plugin's name, from its manifest; its id when the host no longer finds it.
    pub plugin_name: String,
    /// The scopes it was granted, by short name.
    pub scopes: Vec<String>,
}

/// How a sign-in ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConnectEnd {
    /// Whether the account was saved.
    pub connected: bool,
    /// The account saved (new, found again by its subject, or reconnected).
    pub account: Option<AccountId>,
    /// The scopes asked and not granted, by short name: the account is `missingScopes`.
    pub missing_scopes: Vec<String>,
    /// Why it was not saved; `null` when it was.
    pub refusal: Option<AccountsRefusal>,
    /// The words of the refusal, for the person. When it was saved: `null`, or the words that
    /// its tokens were saved but may not survive a power cut (`connected` stays `true`).
    pub words: Option<String>,
}

/// Why an `accounts.*` method was refused (`-32002`), or a sign-in was not saved.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub enum AccountsRefusal {
    /// The secret store is locked: the secrets' own words, so the shell offers **Unlock**.
    Locked,
    /// A sign-in, a revoke or a call failed: the message says why.
    Failed,
    /// A reconnect signed in as someone else in the browser: nothing was saved.
    WrongAccount,
    /// The provider needs the person's own client (Advanced) before **Connect**.
    NeedsOwnClient,
}

impl AccountsRefusal {
    /// The refusal `error` comes to.
    pub fn of(error: &AccountError) -> Self {
        match error {
            AccountError::Locked => Self::Locked,
            AccountError::WrongAccount(_) => Self::WrongAccount,
            AccountError::NeedsOwnClient(_) => Self::NeedsOwnClient,
            _ => Self::Failed,
        }
    }
}

/// `data` of a `-32002` from an `accounts.*` method: `{ "reason": … }`, the same shape as the
/// secrets' refusals, so `locked` reads alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct AccountsRefusalData {
    /// Why.
    pub reason: AccountsRefusal,
}

impl ConnectEnd {
    /// The view of a sign-in's `result`.
    pub fn of(result: &ConnectResult) -> Self {
        match result {
            Ok(outcome) => Self {
                connected: true,
                account: Some(outcome.account.id.clone()),
                missing_scopes: outcome.missing.clone(),
                refusal: None,
                words: outcome.unsure.clone(),
            },
            Err(e) => Self {
                connected: false,
                account: None,
                missing_scopes: Vec::new(),
                refusal: Some(AccountsRefusal::of(e)),
                words: Some(e.to_string()),
            },
        }
    }
}

impl ProviderView {
    /// The view of `state`, with whether a sign-in of it waits and how the last one ended.
    pub fn of(state: &ProviderState, connecting: bool, last: Option<&ConnectResult>) -> Self {
        let p = state.provider;
        let own = state.own_client.as_ref();
        Self {
            id: p.provider_id(),
            name: p.name.to_owned(),
            own_client: own.is_some(),
            client_id: own.map(|c| c.client_id.clone()),
            client_secret_set: own.is_some_and(|c| c.has_secret),
            needs_client_secret: p.client_auth == ClientAuth::SecretPost,
            needs_own_client: state.needs_own_client.is_some(),
            words: state.needs_own_client.clone(),
            connecting,
            last_connect: last.map(ConnectEnd::of),
            scopes: p.scopes.iter().map(ScopeView::of).collect(),
        }
    }
}

impl ScopeView {
    fn of(scope: &ScopeInfo) -> Self {
        Self {
            short: scope.short.to_owned(),
            value: scope.value.to_owned(),
            words: scope.words.to_owned(),
            size: scope.size,
        }
    }
}

impl AccountView {
    /// The view of `account`, `connecting` while its reconnect waits, granted to `used_by`.
    pub fn of(account: Account, connecting: bool, used_by: Vec<AccountUse>) -> Self {
        let (status, words) = match connecting {
            true => (AccountStatus::Connecting, None),
            false => (account.status, account.status_words),
        };
        Self {
            id: account.id,
            provider: account.provider,
            key: account.key,
            label: account.label,
            scopes: account.scopes,
            scopes_wanted: account.scopes_wanted,
            status,
            words,
            expires_at: account.expires_at,
            connected_at: account.connected_at,
            refreshed_at: account.refreshed_at,
            own_client: account.client == ClientRef::Own,
            used_by,
        }
    }
}
