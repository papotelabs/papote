//! The `accounts.*` methods: Settings › Connected accounts (design: Connected accounts › 4, 7),
//! through the core's [`papote_core::accounts::AccountService`] and
//! [`papote_core::accounts::ConnectDesk`]. Every change is published on the topic `accounts`
//! ([`AccountsSnapshot`], `set ["providers"]` and `set ["accounts"]` whole), whoever made it.
//! Only the person's press in Settings reaches them: no agent tool and no plugin request does.
//!
//! | Method | Params | Result |
//! |---|---|---|
//! | `accounts.list` | `{}` | [`AccountsSnapshot`] |
//! | `accounts.connect` | [`AccountsConnectParams`] | [`AccountsConnectResult`] |
//! | `accounts.cancelConnect` | [`AccountsProviderParams`] | `{}` |
//! | `accounts.signOut` | [`AccountsSignOutParams`] | [`AccountsSignOutResult`] |
//! | `accounts.setClient` | [`AccountsSetClientParams`] | [`ProviderView`] |
//! | `accounts.clearClient` | [`AccountsProviderParams`] | [`ProviderView`] |
//! | `accounts.grants` | [`AccountsAccountParams`] | `[`[`AccountUse`]`]` |
//! | `accounts.revokeGrant` | [`AccountsRevokeGrantParams`] | [`AccountsRevokeGrantResult`] |
//!
//! **Revoke a grant** (**Used by**) takes the account from one plugin in one workspace, as the
//! plugin's page's **Remove** does: the host is told, the removal is an Activity entry, and the
//! account stays. A grant given or removed anywhere (a card, an agent, the plugin's page)
//! publishes the topic too, so **Used by** follows.
//!
//! **Connect** (and **Reconnect**, with `account`) answers the address the shell opens in the
//! system browser at once. How the sign-in ends is on the topic: the account's row and status,
//! and the provider's `lastConnect` (saved, or why not: the browser's error, a time-out after 5
//! minutes, `accounts.cancelConnect`, another account signed in on a reconnect).
//!
//! Errors: a provider not in the catalogue, a scope or client id refused, a workspace that does
//! not exist `-32602`; an unknown account `-32001` `unknown-account`; `-32002` with
//! [`AccountsRefusalData`]: `locked` while the secret store is locked (the secrets' own words
//! and shape, so the shell offers **Unlock**), `needsOwnClient` when the provider needs the
//! person's own client first, `failed` otherwise.
//!
//! **Behind `connectedAccounts`** (Settings › Experimental, off by default): while it is off
//! every method answers `-32008` before its params are read, and no sign-in starts; turning it
//! off ends the sign-ins waiting. The accounts stay saved, and the topic still answers them.
//!
//! No token ever reaches the shell: the views are made of rows and the catalogue only.

use crate::account_views::ProviderView;
use crate::account_views::{AccountUse, AccountsRefusal, AccountsRefusalData, AccountsSnapshot};
use crate::error_data::{NotFoundData, data};
use crate::experimental_methods::feature_disabled;
use crate::methods::App;
use crate::rpc::{RpcError, codes, parse_params, to_json};
use papote_core::accounts::{AccountError, ConnectRequest, ProviderId, SecretChange};
use papote_core::experimental::ExperimentalFlag;
use papote_core::ids::{AccountId, WorkspaceSlug};
use papote_core::not_found::NotFoundReason;
use papote_core::plugin::names::PluginId;
use papote_core::secret_store::{SecretStoreError, SecretText};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// Every `accounts.*` method.
const METHODS: [&str; 8] = [
    "accounts.list",
    "accounts.connect",
    "accounts.cancelConnect",
    "accounts.signOut",
    "accounts.setClient",
    "accounts.clearClient",
    "accounts.grants",
    "accounts.revokeGrant",
];

/// `accounts.list` params: none.
#[derive(Debug, Clone, Default, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AccountsListParams {}

/// `accounts.connect` params: **Connect** of a provider, or **Reconnect** of one of its
/// accounts (`account`), asking `scopes` beyond the provider's base ones and the account's own.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AccountsConnectParams {
    /// The provider.
    pub provider: ProviderId,
    /// More scopes, by short name (or written in full).
    #[serde(default)]
    #[ts(optional)]
    pub scopes: Option<Vec<String>>,
    /// The account to reconnect: the browser must sign in as the same person.
    #[serde(default)]
    #[ts(optional)]
    pub account: Option<AccountId>,
}

/// The result of `accounts.connect`: the address the shell opens in the system browser.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AccountsConnectResult {
    /// The provider's sign-in address, with the request's parameters. Never a secret.
    pub address: String,
}

/// `accounts.cancelConnect` and `accounts.clearClient` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AccountsProviderParams {
    /// The provider.
    pub provider: ProviderId,
}

/// `accounts.signOut` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AccountsSignOutParams {
    /// The account.
    pub account: AccountId,
    /// Whether to withdraw Papote's access at the provider too (best effort).
    pub revoke: bool,
}

/// The result of `accounts.signOut`. The account is gone whatever `revoked` says.
#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct AccountsSignOutResult {
    /// Whether the provider withdrew Papote's access.
    pub revoked: bool,
    /// Why not, or where the person withdraws it themselves; `null` when revoked or not asked.
    pub words: Option<String>,
    /// How many plugin grants of the account were removed, across the workspaces.
    pub grants_removed: u32,
}

/// `accounts.setClient` params: the person's own client of a provider (Settings › Connected
/// accounts › Advanced), which takes precedence over Papote's.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
#[ts(export)]
pub struct AccountsSetClientParams {
    /// The provider.
    pub provider: ProviderId,
    /// The client id: 1 to 256 visible characters.
    pub client_id: String,
    /// Its client secret, saved in the secret store; left out, the one saved is kept.
    #[serde(default)]
    #[ts(optional)]
    pub client_secret: Option<SecretText>,
}

/// `accounts.grants` params.
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AccountsAccountParams {
    /// The account.
    pub account: AccountId,
}

/// `accounts.revokeGrant` params: one plugin's grant of the account in one workspace, as
/// **Used by** lists it ([`AccountUse`]).
#[derive(Debug, Clone, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct AccountsRevokeGrantParams {
    /// The account.
    pub account: AccountId,
    /// The plugin granted it.
    pub plugin: PluginId,
    /// The workspace it was granted in.
    pub workspace: WorkspaceSlug,
}

/// The result of `accounts.revokeGrant`.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
pub struct AccountsRevokeGrantResult {
    /// Whether a grant was removed: `false` when the plugin held none of the account there
    /// (already removed, or never granted), which changes nothing.
    pub removed: bool,
}

impl From<AccountError> for RpcError {
    fn from(e: AccountError) -> Self {
        let message = e.to_string();
        match e {
            // The secrets' refusal, words and data alike.
            AccountError::Locked => SecretStoreError::Locked.into(),
            AccountError::UnknownProvider(_) | AccountError::Invalid(_) => {
                RpcError::new(codes::INVALID_PARAMS, message)
            }
            AccountError::NotFound(_) => RpcError {
                code: codes::NOT_FOUND,
                message,
                data: data(&NotFoundData {
                    reason: NotFoundReason::UnknownAccount,
                }),
            },
            // Saved, but not sure to survive a power cut: the store's own words, as
            // `secrets.*` answers them.
            AccountError::Store(_) | AccountError::NotDurable(_) => {
                RpcError::new(codes::INTERNAL, message)
            }
            other => RpcError {
                code: codes::CONFLICT,
                message,
                data: data(&AccountsRefusalData {
                    reason: AccountsRefusal::of(&other),
                }),
            },
        }
    }
}

impl App {
    /// `accounts.*` methods; `None` for another method.
    pub(crate) async fn call_account_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        if !METHODS.contains(&method) {
            return None;
        }
        if !self.experimental.now().connected_accounts {
            return Some(Err(feature_disabled(ExperimentalFlag::ConnectedAccounts)));
        }
        Some(match method {
            "accounts.list" => self.accounts_list(params).await,
            "accounts.connect" => self.accounts_connect(params).await,
            "accounts.cancelConnect" => self.accounts_cancel(params),
            "accounts.signOut" => self.accounts_sign_out(params).await,
            "accounts.setClient" => self.accounts_set_client(params).await,
            "accounts.clearClient" => self.accounts_clear_client(params).await,
            "accounts.revokeGrant" => self.accounts_revoke_grant(params).await,
            _ => self.accounts_grants(params).await,
        })
    }

    async fn accounts_list(&self, params: Value) -> Result<Value, RpcError> {
        let _: AccountsListParams = parse_params(params)?;
        let snapshot: AccountsSnapshot = self.accounts.snapshot().await?;
        to_json(snapshot)
    }

    async fn accounts_connect(&self, params: Value) -> Result<Value, RpcError> {
        let p: AccountsConnectParams = parse_params(params)?;
        let request = ConnectRequest {
            provider: p.provider,
            scopes: p.scopes.unwrap_or_default(),
            account: p.account,
        };
        let address = self.accounts.desk.connect(request).await?;
        // Settings shows it connecting: the desk tells of the sign-in's end only.
        self.accounts.publish_soon();
        to_json(AccountsConnectResult { address })
    }

    fn accounts_cancel(&self, params: Value) -> Result<Value, RpcError> {
        let p: AccountsProviderParams = parse_params(params)?;
        // The sign-in ends `cancelled`, which the topic tells.
        self.accounts.desk.cancel(&p.provider);
        Ok(json!({}))
    }

    async fn accounts_sign_out(&self, params: Value) -> Result<Value, RpcError> {
        let p: AccountsSignOutParams = parse_params(params)?;
        let out = self.accounts.service.sign_out(&p.account, p.revoke).await?;
        to_json(AccountsSignOutResult {
            revoked: out.revoked,
            words: out.words,
            grants_removed: u32::try_from(out.grants_removed).unwrap_or(u32::MAX),
        })
    }

    async fn accounts_set_client(&self, params: Value) -> Result<Value, RpcError> {
        let p: AccountsSetClientParams = parse_params(params)?;
        let secret = match p.client_secret {
            Some(value) => SecretChange::Set(value),
            None => SecretChange::Keep,
        };
        let service = &self.accounts.service;
        let state = service
            .set_own_client(&p.provider, &p.client_id, secret)
            .await?;
        to_json(self.accounts.provider_view(&state))
    }

    async fn accounts_clear_client(&self, params: Value) -> Result<Value, RpcError> {
        let p: AccountsProviderParams = parse_params(params)?;
        let state = self.accounts.service.clear_own_client(&p.provider).await?;
        let view: ProviderView = self.accounts.provider_view(&state);
        to_json(view)
    }

    async fn accounts_grants(&self, params: Value) -> Result<Value, RpcError> {
        let p: AccountsAccountParams = parse_params(params)?;
        let grants: Vec<AccountUse> = self.accounts.grants(&p.account).await?;
        to_json(grants)
    }

    async fn accounts_revoke_grant(&self, params: Value) -> Result<Value, RpcError> {
        let p: AccountsRevokeGrantParams = parse_params(params)?;
        let service = &self.accounts.service;
        let removed = service
            .revoke_grant(&p.account, &p.workspace, &p.plugin)
            .await?;
        // The gateway's hook publishes after a removal too; this one also answers a `false`,
        // so a page that showed a stale grant reads the truth.
        self.accounts.publish_soon();
        to_json(AccountsRevokeGrantResult { removed })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_error_is_the_refusal_the_page_reads() {
        let locked: RpcError = AccountError::Locked.into();
        let secrets: RpcError = SecretStoreError::Locked.into();
        assert_eq!(
            (locked.code, &locked.data, &locked.message),
            (secrets.code, &secrets.data, &secrets.message)
        );
        assert_eq!(locked.data, Some(json!({ "reason": "locked" })));
        let own: RpcError = AccountError::NeedsOwnClient("enter it".into()).into();
        assert_eq!(own.code, codes::CONFLICT);
        assert_eq!(own.data, Some(json!({ "reason": "needsOwnClient" })));
        let wrong: RpcError = AccountError::WrongAccount("other".into()).into();
        assert_eq!(wrong.data, Some(json!({ "reason": "wrongAccount" })));
        let failed: RpcError = AccountError::Unavailable("later".into()).into();
        assert_eq!(failed.data, Some(json!({ "reason": "failed" })));
        let id =
            AccountId::parse("ac_01JD3X9A2K0000000000000000").unwrap_or_else(|e| panic!("{e}"));
        let gone: RpcError = AccountError::NotFound(id).into();
        assert_eq!(gone.code, codes::NOT_FOUND);
        assert_eq!(gone.data, Some(json!({ "reason": "unknown-account" })));
        let bad: RpcError = AccountError::UnknownProvider("x".into()).into();
        assert_eq!((bad.code, bad.data), (codes::INVALID_PARAMS, None));
        // Saved but unsure: the store's words, as `secrets.*` answers them, never a refusal.
        let words = SecretStoreError::NotDurable("no flush".into()).to_string();
        let unsure: RpcError =
            AccountError::from(SecretStoreError::NotDurable("no flush".into())).into();
        let secrets: RpcError = SecretStoreError::NotDurable("no flush".into()).into();
        assert_eq!((unsure.code, &unsure.message), (secrets.code, &words));
        assert_eq!(unsure.data, None);
    }
}
