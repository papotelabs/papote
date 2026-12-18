//! The `account.*` family (design: Connected accounts › 5.4, 5.5;
//! [`papote_core::plugin::accounts`]), answered for a wasm plugin's runner and a native (power)
//! plugin's backend by one set of rules:
//! - **The grant is read from the record** at each request (widened by what is lent): an account
//!   is used only when the plugin's Granted list in its workspace holds `account:<p>/<key>`,
//!   with the scopes recorded there. A runner checked nothing of it: this is the check.
//! - `account.token`: a runner names the host it sends the token to, checked again here against
//!   the provider's API hosts and, first of all, the person's Blocked `network:` items (the
//!   account grant implies the host only where nothing blocks it); a native backend gets the
//!   token itself, as it gets a secret, each
//!   read logged in Activity (`interface: "secrets"`, target `account:<p>/<key>`), never the
//!   value. A runner logs its requests itself, with the account, host and path.
//! - `account.rejected` (runner): the provider answered `401` to the token last served to this
//!   process for the account, which is marked stale, so the next token is renewed.
//! - `account.list`: the accounts the grant holds, with their status; never another.
//! - `account.ensure`: [`crate::requests_account_ensure`].
//!
//! A refusal is `-32001` whose words end with the code a plugin tests
//! ([`AccountRefusal::sentence`]). While the source says accounts are off
//! ([`PluginAccountSource::available`]), every request is refused that way first.

use crate::callers::Callers;
use crate::host::Inner;
use crate::requests::{Answer, Requests};
use crate::requests_secret::LogActivity;
use crate::rpc_codes::{INVALID_PARAMS, NO_METHOD, REFUSED};
use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::{Act, Decision, Item};
use papote_core::plugin::accounts::{
    ACCOUNT_ENSURE, ACCOUNT_LIST, ACCOUNT_PREFIX, ACCOUNT_REJECTED, ACCOUNT_TOKEN,
    AccountReference, AccountRefusal, AccountRejectedParams, AccountTokenAnswer,
    AccountTokenParams, PluginAccount, PluginAccountSource, PluginAccountStatus,
};
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::added::PluginGrant;
use papote_core::plugin::names::PluginId;
use papote_core::secret_store::SecretText;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

/// What answers one process's `account.*` requests: its plugin and workspace fixed when made,
/// so it can only ever use its own grant.
#[derive(Clone)]
pub(crate) struct AccountAccess {
    /// The host: the grant, the manifest, the desk and the accounts, read at each request.
    pub inner: Weak<Inner>,
    /// Who each message the process serves is for (`account.ensure`).
    pub callers: Callers,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
    /// The token last served to this process per account (`<provider>/<key>`), so a `401`
    /// reported without it marks the right one stale.
    pub served: Arc<Mutex<HashMap<String, SecretText>>>,
    /// A native backend's: where each token read is logged. `None` for a runner, which logs
    /// its requests itself.
    pub native_log: Option<LogActivity>,
}

/// `requests` that also answers the `account.*` family from `access`.
pub(crate) fn with_accounts(requests: Requests, access: AccountAccess) -> Requests {
    Arc::new(move |method, params| {
        if !method.starts_with(ACCOUNT_PREFIX) {
            return requests(method, params);
        }
        let access = access.clone();
        crate::requests::plain(answer(access, method, params))
    })
}

async fn answer(access: AccountAccess, method: String, params: Value) -> Answer {
    // Connected accounts may be off altogether (the server's experimental flag): no account
    // request of a plugin is answered then.
    if let Ok(inner) = access.inner() {
        inner
            .accounts()
            .available()
            .await
            .map_err(|e| refused(&e))?;
    }
    match method.as_str() {
        ACCOUNT_TOKEN => token(&access, params).await,
        ACCOUNT_LIST => list(&access).await,
        ACCOUNT_REJECTED if access.native_log.is_none() => rejected(&access, params).await,
        ACCOUNT_ENSURE => crate::requests_account_ensure::ensure(&access, params).await,
        _ => Err((NO_METHOD, format!("the core answers no {method:?}"))),
    }
}

fn refused(refusal: &AccountRefusal) -> (i64, String) {
    (REFUSED, refusal.sentence())
}

impl AccountAccess {
    /// The host, or why not.
    pub(crate) fn inner(&self) -> Result<Arc<Inner>, (i64, String)> {
        self.inner
            .upgrade()
            .ok_or_else(|| (REFUSED, "the core is stopping".into()))
    }

    /// The plugin's grant in its workspace now.
    pub(crate) fn grant(&self, inner: &Inner) -> Result<PluginGrant, (i64, String)> {
        inner
            .widened_grant(&self.ws, self.plugin.as_str())
            .ok_or_else(|| (REFUSED, "the plugin is not added to this workspace".into()))
    }
}

/// The scopes `grant` records with `reference`'s account, when it grants it (and the person did
/// not block it).
pub(crate) fn granted_scopes(
    grant: &PluginGrant,
    reference: &AccountReference,
) -> Result<Vec<String>, AccountRefusal> {
    let item = reference.item();
    let holds = grant.granted_items().contains(item)
        && Act::new(item.clone()).is_ok_and(|act| grant.decide(&act) == Decision::Granted);
    if holds {
        Ok(grant.account_scopes(item))
    } else {
        Err(AccountRefusal::NotGranted(reference.target().to_owned()))
    }
}

/// Refuses `reference`'s token for `host` when `grant`'s Blocked list covers reaching it
/// (`network:https://<host>`, or a glob over it).
fn check_not_blocked(
    grant: &PluginGrant,
    reference: &AccountReference,
    host: &str,
) -> Result<(), AccountRefusal> {
    let bare = host.strip_suffix('.').unwrap_or(host).to_ascii_lowercase();
    let blocked = Item::parse(&format!("network:https://{bare}"))
        .ok()
        .and_then(|item| Act::new(item).ok())
        .is_some_and(|act| grant.decide(&act) == Decision::Blocked);
    if blocked {
        return Err(AccountRefusal::HostNotAllowed {
            target: reference.target().to_owned(),
            why: format!(
                "the person blocked this plugin from reaching https://{bare}; nothing was sent"
            ),
        });
    }
    Ok(())
}

fn parse<T: serde::de::DeserializeOwned>(method: &str, params: Value) -> Result<T, (i64, String)> {
    serde_json::from_value(params).map_err(|e| (INVALID_PARAMS, format!("{method}: {e}")))
}

async fn token(access: &AccountAccess, params: Value) -> Answer {
    let params: AccountTokenParams = parse(ACCOUNT_TOKEN, params)?;
    let inner = access.inner()?;
    let found = served_token(access, &inner, &params).await;
    if let Some(log) = &access.native_log {
        let target = format!("account:{}", params.account);
        let (outcome, reason) = match &found {
            Ok(_) => (ActivityOutcome::Allowed, None),
            Err(e @ (AccountRefusal::NotGranted(_) | AccountRefusal::BeyondGrant { .. })) => {
                (ActivityOutcome::Refused, Some(e.to_string()))
            }
            Err(e) => (ActivityOutcome::Failed, Some(e.to_string())),
        };
        let activity = Activity::one(
            access.ws.clone(),
            &access.plugin,
            ActivityInterface::Secrets,
            target,
            outcome,
            0,
            reason,
        );
        log(activity);
    }
    let (ws, plugin) = (&access.ws, &access.plugin);
    match found {
        Ok(answer) => {
            // The account is in the Activity row; no log line carries a token or its name.
            eprintln!("papote-server: plugin {plugin} in {ws} was served an account credential");
            serde_json::to_value(answer).map_err(|e| (REFUSED, e.to_string()))
        }
        Err(e) => {
            eprintln!("papote-server: plugin {plugin} in {ws}: account refused: {e}");
            Err(refused(&e))
        }
    }
}

/// The token `params` asks for, after the grant and (for a runner) the host are checked.
async fn served_token(
    access: &AccountAccess,
    inner: &Inner,
    params: &AccountTokenParams,
) -> Result<AccountTokenAnswer, AccountRefusal> {
    let reference = AccountReference::parse(&params.account)?;
    let grant = inner
        .widened_grant(&access.ws, access.plugin.as_str())
        .ok_or_else(|| AccountRefusal::NotGranted(reference.target().to_owned()))?;
    if access.native_log.is_none() {
        // A runner says where the token goes: checked again here, whatever it checked. The
        // person's Blocked `network:` items come first: an account grant implies its API host
        // for the request, never over a host the person blocked.
        let host = params.host.as_deref().unwrap_or_default();
        reference.check_host(true, host, 443)?;
        check_not_blocked(&grant, &reference, host)?;
    }
    let scopes = granted_scopes(&grant, &reference)?;
    let token = inner.accounts().token(&reference, &scopes).await?;
    let mut served = access.served.lock().unwrap_or_else(|p| p.into_inner());
    served.insert(reference.target().to_owned(), token.value.clone());
    Ok(AccountTokenAnswer::from(&token))
}

async fn rejected(access: &AccountAccess, params: Value) -> Answer {
    let params: AccountRejectedParams = parse(ACCOUNT_REJECTED, params)?;
    let reference = AccountReference::parse(&params.account).map_err(|e| refused(&e))?;
    let sent = access
        .served
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .get(reference.target())
        .cloned();
    if let Some(sent) = sent {
        let inner = access.inner()?;
        inner.accounts().rejected(&reference, &sent).await;
        eprintln!(
            "papote-server: plugin {} in {}: the provider rejected the token of {}; it is \
             renewed before its next use",
            access.plugin,
            access.ws,
            reference.target()
        );
    }
    Ok(json!({}))
}

async fn list(access: &AccountAccess) -> Answer {
    let inner = access.inner()?;
    let grant = access.grant(&inner)?;
    let accounts = inner.accounts().accounts().await.map_err(|e| refused(&e))?;
    let listed: Vec<PluginAccount> = grant
        .account_grants()
        .into_iter()
        .filter_map(|g| {
            let reference = AccountReference::parse(g.item.target()).ok()?;
            let row = accounts.iter().find(|a| {
                a.provider.as_str() == reference.provider().id && a.key.as_str() == reference.key()
            });
            Some(PluginAccount {
                account: reference.target().to_owned(),
                provider: reference.provider().id.to_owned(),
                label: row.map_or_else(|| reference.key().to_owned(), |a| a.label.clone()),
                scopes: g.scopes,
                status: PluginAccountStatus::from(row.map(|a| a.status)),
            })
        })
        .collect();
    Ok(json!({ "accounts": listed }))
}

impl Inner {
    /// What answers the `account.*` requests of `plugin` in `ws`: a runner's when `native_log`
    /// is `None`, else a native backend's, each token read logged there.
    pub(crate) fn account_access(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        callers: &Callers,
        native_log: Option<LogActivity>,
    ) -> AccountAccess {
        AccountAccess {
            inner: self.me.clone(),
            callers: callers.clone(),
            ws: ws.clone(),
            plugin: plugin.clone(),
            served: Arc::default(),
            native_log,
        }
    }

    /// Where the accounts are read now ([`crate::Host::set_accounts`]).
    pub(crate) fn accounts(&self) -> Arc<dyn PluginAccountSource> {
        crate::host::read(&self.accounts).clone()
    }
}

#[cfg(test)]
#[path = "requests_account_tests.rs"]
mod tests;
