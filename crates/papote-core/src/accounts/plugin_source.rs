//! The [`AccountService`] as plugins reach it (design: Connected accounts › 5.4): through the
//! plugin host, which has checked the plugin's grant already. An account is found by its
//! provider and key, the scopes the plugin was granted must all be among the account's, and the
//! token comes from [`AccountService::grant_token`]: narrowed to the grant's scopes, or, from a
//! provider that cannot narrow, the account's own only while the grant covers every scope it
//! holds ([`super::narrow`]).

use super::access::AccessToken;
use super::catalogue::Provider;
use super::narrow::beyond_grant;
use super::ports::AccountError;
use super::record::Account;
use super::service::AccountService;
use crate::plugin::accounts::{AccountReference, AccountRefusal, PluginAccountSource};
use crate::secret_store::SecretText;
use async_trait::async_trait;

/// The scopes of `granted` (as a grant names them) that `account` was not given.
pub fn missing_scopes(provider: &Provider, account: &Account, granted: &[String]) -> Vec<String> {
    granted
        .iter()
        .filter(|s| !Provider::grants(&account.scopes, provider.scope_value(s)))
        .cloned()
        .collect()
}

/// `e`, for the account `target`, as a plugin is told it.
fn refusal(target: &str, e: AccountError) -> AccountRefusal {
    match e {
        AccountError::NotFound(_) => AccountRefusal::Missing(target.to_owned()),
        AccountError::NeedsSignIn(words) => AccountRefusal::NeedsSignIn {
            target: target.to_owned(),
            words,
        },
        AccountError::Locked => AccountRefusal::StoreLocked,
        other => AccountRefusal::Unavailable(other.to_string()),
    }
}

impl AccountService {
    /// The account `reference` names, as of now.
    async fn find(&self, reference: &AccountReference) -> Result<Account, AccountRefusal> {
        let target = reference.target();
        self.accounts()
            .await
            .map_err(|e| refusal(target, e))?
            .into_iter()
            .find(|a| {
                a.provider.as_str() == reference.provider().id && a.key.as_str() == reference.key()
            })
            .ok_or_else(|| AccountRefusal::Missing(target.to_owned()))
    }
}

#[async_trait]
impl PluginAccountSource for AccountService {
    async fn accounts(&self) -> Result<Vec<Account>, AccountRefusal> {
        AccountService::accounts(self)
            .await
            .map_err(|e| refusal("", e))
    }

    async fn token(
        &self,
        reference: &AccountReference,
        scopes: &[String],
    ) -> Result<AccessToken, AccountRefusal> {
        let account = self.find(reference).await?;
        let provider = reference.provider();
        let target = reference.target();
        let missing = missing_scopes(provider, &account, scopes);
        if !missing.is_empty() {
            return Err(AccountRefusal::MissingScopes {
                target: target.to_owned(),
                scopes: missing,
            });
        }
        if !provider.narrows {
            // One token per account: given only while the grant covers all it can do.
            let beyond = beyond_grant(provider, &account.scopes, scopes);
            if !beyond.is_empty() {
                return Err(AccountRefusal::BeyondGrant {
                    target: target.to_owned(),
                    scopes: beyond,
                });
            }
        }
        self.grant_token(&account.id, scopes)
            .await
            .map_err(|e| refusal(target, e))
    }

    async fn rejected(&self, reference: &AccountReference, sent: &SecretText) {
        if let Ok(account) = self.find(reference).await {
            self.mark_rejected(&account.id, sent);
        }
    }
}
