//! A sign-in's two ends in the service (design: Connected accounts › 4.2-4.4): what it asks
//! ([`AccountService::prepare_connect`]: the client, the scopes, the provider's parameters),
//! and what it leaves ([`AccountService::save_connected`]: the subject checked on a reconnect,
//! the account found again by its subject on a connect, the key chosen once, the blob saved
//! before the row).

use super::catalogue::{EmailCheck, Provider};
use super::id::{AccountKey, ProviderId};
use super::ports::{AccountError, ConnectPlan, Connected};
use super::record::{Account, AccountStatus};
use super::service::{AccountService, find_provider, lock};
use crate::ids::AccountId;
use crate::oauth::ClientRef;
use crate::secret_store::saved;

/// Longest scope name a sign-in takes.
pub const MAX_SCOPE: usize = 256;

/// What the person asked: a provider, scopes by short name (or written in full), and the
/// account to reconnect (`None`: connect one, new or found again by its subject).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectRequest {
    /// The provider.
    pub provider: ProviderId,
    /// The scopes asked beyond the provider's base ones.
    pub scopes: Vec<String>,
    /// The account to reconnect.
    pub account: Option<AccountId>,
}

/// What a sign-in waiting for the browser remembers, to save what comes back.
#[derive(Debug, Clone)]
pub struct PendingConnect {
    /// The provider.
    pub provider: &'static Provider,
    /// The account reconnected.
    pub account: Option<AccountId>,
    /// The scopes' values asked beyond the base ones: those not granted are *missing*.
    pub asked: Vec<String>,
    /// Whose client was used.
    pub client: ClientRef,
}

/// How a sign-in that came back was saved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConnectOutcome {
    /// The account, as saved.
    pub account: Account,
    /// The scopes asked and not granted, by short name.
    pub missing: Vec<String>,
    /// The tokens were saved but may not survive a power cut, in the store's words: the
    /// account is connected all the same, and the person is told.
    pub unsure: Option<String>,
}

impl AccountService {
    /// The plan of a sign-in of `request`, back to `redirect_uri`. Refused at once while the
    /// store is locked (the tokens could not be saved), and when the provider needs the
    /// person's own client.
    pub async fn prepare_connect(
        &self,
        request: &ConnectRequest,
        redirect_uri: &str,
    ) -> Result<(ConnectPlan, PendingConnect), AccountError> {
        if self.ports.secrets.is_locked().await {
            return Err(AccountError::Locked);
        }
        let entry = find_provider(&request.provider)?;
        let account = match &request.account {
            Some(id) => {
                let account = self.account(id).await?;
                if account.provider != request.provider {
                    return Err(AccountError::Invalid(format!(
                        "{} is not a {} account",
                        account.label, entry.name
                    )));
                }
                Some(account)
            }
            None => None,
        };
        let mut asked: Vec<String> = Vec::new();
        for name in &request.scopes {
            check_scope(name)?;
            let value = entry.scope_value(name);
            if !entry.base_scopes.contains(&value) && !asked.iter().any(|a| a == value) {
                asked.push(value.to_owned());
            }
        }
        let client = self.client_for(entry).await?;
        let mut scopes: Vec<String> = Vec::new();
        let had = account
            .iter()
            .flat_map(|a| a.scopes.iter().chain(&a.scopes_wanted));
        let base = entry.base_scopes.iter().map(|s| (*s).to_owned());
        for scope in base.chain(asked.iter().cloned()).chain(had.cloned()) {
            if !scopes.contains(&scope) {
                scopes.push(scope);
            }
        }
        let mut extra: Vec<(String, String)> = pairs(entry.extra_authorize);
        if let Some(account) = &account {
            let more = asked.iter().any(|s| !Provider::grants(&account.scopes, s));
            if more {
                extra.extend(pairs(entry.extra_more_scopes));
            }
            if entry.login_hint && account.label.contains('@') {
                extra.push(("login_hint".into(), account.label.clone()));
            }
        }
        let pending = PendingConnect {
            provider: entry,
            account: request.account.clone(),
            asked,
            client: client.which,
        };
        let plan = ConnectPlan {
            provider: entry,
            client,
            redirect_uri: redirect_uri.to_owned(),
            scopes,
            extra,
        };
        Ok((plan, pending))
    }

    /// Saves a sign-in that came back. A reconnect must be the same subject, else nothing is
    /// saved ([`AccountError::WrongAccount`]); a connect of a subject already connected updates
    /// that account. The blob is saved before the row, so a row never points to no tokens.
    pub async fn save_connected(
        &self,
        pending: &PendingConnect,
        connected: Connected,
    ) -> Result<ConnectOutcome, AccountError> {
        let Connected {
            mut tokens,
            identity,
        } = connected;
        let entry = pending.provider;
        let provider = entry.provider_id();
        let all = self.ports.store.accounts().await?;
        let shown = identity
            .email
            .clone()
            .or_else(|| identity.name.clone())
            .unwrap_or_else(|| "another account".into());
        let existing = match &pending.account {
            Some(id) => {
                let account = all
                    .iter()
                    .find(|a| a.id == *id)
                    .cloned()
                    .ok_or_else(|| AccountError::NotFound(id.clone()))?;
                if account.subject != identity.subject {
                    return Err(AccountError::WrongAccount(format!(
                        "you signed in as {shown} in the browser; Papote kept {} as it was",
                        account.label
                    )));
                }
                Some(account)
            }
            None => all
                .iter()
                .find(|a| a.provider == provider && a.subject == identity.subject)
                .cloned(),
        };
        let now = self.ports.clock.now();
        tokens.subject = Some(identity.subject.clone());
        tokens.client = Some(pending.client);
        let missing_values: Vec<String> = pending
            .asked
            .iter()
            .filter(|s| !Provider::grants(&tokens.scopes, s))
            .cloned()
            .collect();
        let missing: Vec<String> = missing_values
            .iter()
            .map(|v| entry.scope(v).map_or(v.as_str(), |s| s.short).to_owned())
            .collect();
        let (status, words) = if missing.is_empty() {
            (AccountStatus::Ready, None)
        } else {
            let words = format!("{} did not grant: {}", entry.name, missing.join(", "));
            (AccountStatus::MissingScopes, Some(words))
        };
        let label = identity.email.clone().or_else(|| identity.name.clone());
        let account = match existing {
            Some(mut account) => {
                if let Some(label) = label {
                    account.label = label;
                }
                account
            }
            None => {
                // A directory's address (Microsoft) is the key the person reads too, though its
                // tenant sets it: the account is still its subject, found and checked by it.
                let claimed = entry.identity.verified == EmailCheck::Claimed;
                let verified = identity
                    .email
                    .as_deref()
                    .filter(|_| identity.email_verified || claimed);
                let key = AccountKey::choose(verified, &identity.subject, |k| {
                    all.iter().any(|a| a.provider == provider && a.key == *k)
                })
                .ok_or_else(|| {
                    AccountError::Failed(format!(
                        "{} named this account in a way Papote cannot keep",
                        entry.name
                    ))
                })?;
                Account {
                    id: AccountId::generate(self.ports.ids.as_ref()),
                    provider: provider.clone(),
                    label: label.unwrap_or_else(|| key.to_string()),
                    key,
                    subject: identity.subject.clone(),
                    scopes: Vec::new(),
                    scopes_wanted: Vec::new(),
                    status,
                    status_words: None,
                    expires_at: None,
                    connected_at: now,
                    refreshed_at: None,
                    client: pending.client,
                }
            }
        };
        let account = Account {
            scopes: tokens.scopes.clone(),
            scopes_wanted: missing_values,
            status,
            status_words: words,
            expires_at: tokens.expires_at,
            refreshed_at: Some(now),
            client: pending.client,
            ..account
        };
        let turn = self.turn(&account.id);
        let _turn = turn.lock().await;
        // Saved but not sure to survive a power cut: the account is connected all the same, so
        // the row follows, then the doubt is told.
        let unsure = saved(self.save_tokens(&account.id, &tokens).await)?;
        if let Err(e) = self.ports.store.put_account(&account).await {
            if pending.account.is_none() && !all.iter().any(|a| a.id == account.id) {
                // A first connect leaves no tokens without a row.
                let key = super::id::AccountSecret::Tokens(account.id.clone());
                let _ = self.ports.secrets.put(&key, None).await;
            }
            return Err(e);
        }
        self.forget(&account.id);
        lock(&self.stale).remove(&account.id);
        self.changed(&account, Some(account.status));
        // Constant words in the log: neither the account's id nor the error (which may carry
        // it); the person reads the error in the answer.
        let unsure = unsure.map(|e| {
            eprintln!(
                "papote-core: an account was connected and its tokens saved, but they may not \
                 survive a power cut: the secret store's folder could not be flushed to disk"
            );
            e.to_string()
        });
        Ok(ConnectOutcome {
            account,
            missing,
            unsure,
        })
    }
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

/// Whether `name` may be sent as a scope: visible characters, no space, at most
/// [`MAX_SCOPE`].
fn check_scope(name: &str) -> Result<(), AccountError> {
    if name.is_empty() || name.len() > MAX_SCOPE || !name.chars().all(|c| c.is_ascii_graphic()) {
        return Err(AccountError::Invalid(format!(
            "a scope is 1 to {MAX_SCOPE} visible characters with no space: {:?} is not one",
            name.chars().take(64).collect::<String>()
        )));
    }
    Ok(())
}
