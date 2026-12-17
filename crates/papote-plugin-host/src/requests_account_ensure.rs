//! `account.ensure` (design: Connected accounts › 5.3, 5.5): a plugin asks, while it serves an
//! agent's tool call, for an account of a provider its manifest requests.
//!
//! 1. **The manifest.** The provider must be one the manifest requests (`account:<provider>`),
//!    and the scopes asked must be among those it declares: the grant takes all the declared ones
//!    (all or nothing, design § 10 Q3), never more.
//! 2. **Granted already.** An account of the provider granted with the declared scopes (the one
//!    named, when the plugin names one) is answered at once.
//! 3. **Which account.** The one the plugin names, else the provider's one connected account.
//!    None connected is `account-missing`: only the person connects one, in Settings; several,
//!    and none named, are refused, naming no account (the plugin sees only what it is granted).
//! 4. **The card.** Asked as a runner's held access is ([`crate::requests_grant`]): the person's
//!    Blocked list refuses at once; only an agent's tool call can be asked; the agent's approval
//!    level and the person answer through the engine, with the account card. The call's clock
//!    stops meanwhile.

use crate::callers::Caller;
use crate::requests::Answer;
use crate::requests_account::{AccountAccess, granted_scopes};
use crate::rpc_codes::{INVALID_PARAMS, REFUSED};
use papote_core::accounts::catalogue::provider;
use papote_core::permission_items::account::{check_scopes, scopes_cover};
use papote_core::permission_items::{Act, Decision};
use papote_core::plugin::accounts::{
    ACCOUNT_ENSURE, AccountEnsureParams, AccountReference, AccountRefusal, declared_request,
};
use papote_core::plugin::grant_desk::{GrantAnswer, GrantAsk};
use serde_json::{Value, json};

/// Where the person connects an account.
const CONNECT_PLACE: &str = "Settings › Connected accounts";

fn refused(refusal: &AccountRefusal) -> (i64, String) {
    (REFUSED, refusal.sentence())
}

fn invalid(why: String) -> (i64, String) {
    (INVALID_PARAMS, format!("{ACCOUNT_ENSURE}: {why}"))
}

/// Answers `account.ensure` with `params`: a runner's relayed request, or a native backend's
/// with `serving` beside its params.
pub(crate) async fn ensure(access: &AccountAccess, params: Value) -> Answer {
    let (serving, params) = if access.native_log.is_none() {
        crate::requests_confirm::relayed_params(ACCOUNT_ENSURE, params)?
    } else {
        crate::requests_confirm::native_params(ACCOUNT_ENSURE, params)?
    };
    let params: AccountEnsureParams =
        serde_json::from_value(params).map_err(|e| invalid(e.to_string()))?;
    let inner = access.inner()?;
    let entry = provider(&params.provider)
        .ok_or_else(|| invalid(format!("Papote has no provider {:?}", params.provider)))?;
    let requests = inner
        .entry(access.plugin.as_str())
        .and_then(|e| e.manifest.as_ref().ok().map(|m| m.requests.clone()))
        .unwrap_or_default();
    let declared = declared_request(&requests, entry.id)
        .map(|r| r.scopes.clone())
        .ok_or_else(|| {
            invalid(format!(
                "the plugin's manifest does not request account:{}: add it to `permissions`",
                entry.id
            ))
        })?;
    let asked = check_scopes(entry, &params.scopes).map_err(invalid)?;
    if !scopes_cover(&declared, &asked) {
        return Err(invalid(format!(
            "the manifest declares the scopes {} for account:{}; ask among those",
            declared.join(" "),
            entry.id
        )));
    }
    let named = match &params.account {
        Some(key) => {
            Some(AccountReference::parse(&format!("{}/{key}", entry.id)).map_err(|e| refused(&e))?)
        }
        None => None,
    };
    // Granted already with the declared scopes: nothing to ask.
    let grant = access.grant(&inner)?;
    let covered = |r: &AccountReference| {
        granted_scopes(&grant, r).is_ok_and(|scopes| scopes_cover(&scopes, &declared))
    };
    let granted = grant
        .account_grants()
        .into_iter()
        .filter_map(|g| AccountReference::parse(g.item.target()).ok())
        .filter(|r| r.provider().id == entry.id)
        .find(|r| covered(r) && named.as_ref().is_none_or(|n| n == r));
    if let Some(r) = granted {
        return Ok(json!({ "account": r.target() }));
    }
    let reference = match named {
        Some(r) => r,
        None => one_connected(access, entry).await?,
    };
    // The person's Blocked list answers first, with no card.
    if Act::new(reference.item().clone()).is_ok_and(|a| grant.decide(&a) == Decision::Blocked) {
        return Err(refused(&AccountRefusal::NotGranted(
            reference.target().to_owned(),
        )));
    }
    let not_granted = |why: &str| {
        (
            REFUSED,
            format!(
                "{why}; {}",
                AccountRefusal::NotGranted(reference.target().to_owned()).code()
            ),
        )
    };
    let caller = serving.and_then(|id| access.callers.of(id).map(|c| (id, c)));
    let Some((serving, Caller::Tool(conversation, _))) = caller else {
        return Err(not_granted(
            "an account is asked for only while the plugin serves an agent's tool call",
        ));
    };
    let desk = inner.grant_desk();
    // Held before the question is visible, so the call's clock never runs while it waits.
    let _held = access.callers.hold(serving);
    let act = Act::new(reference.item().clone()).map_err(|e| invalid(e.to_string()))?;
    let asked = desk.ask(GrantAsk {
        workspace: access.ws.clone(),
        plugin: access.plugin.clone(),
        conversation,
        act,
    });
    let Ok(asked) = asked else {
        return Err(not_granted("nobody can be asked now"));
    };
    match asked.await {
        GrantAnswer::Granted => Ok(json!({ "account": reference.target() })),
        GrantAnswer::Refused(message) => Err(not_granted(&message)),
    }
}

/// The one account of `entry` connected, as the plugin may be offered it.
async fn one_connected(
    access: &AccountAccess,
    entry: &'static papote_core::accounts::Provider,
) -> Result<AccountReference, (i64, String)> {
    let inner = access.inner()?;
    let all = inner.accounts().accounts().await.map_err(|e| refused(&e))?;
    let keys: Vec<String> = all
        .iter()
        .filter(|a| a.provider.as_str() == entry.id)
        .map(|a| format!("{}/{}", entry.id, a.key))
        .collect();
    let name = entry.name;
    match keys.as_slice() {
        [one] => AccountReference::parse(one).map_err(|e| refused(&e)),
        [] => Err((
            REFUSED,
            format!(
                "no {name} account is connected in Papote: only the person connects one, in \
                 {CONNECT_PLACE}; account-missing"
            ),
        )),
        _ => Err((
            REFUSED,
            format!(
                "several {name} accounts are connected: name the one to use (`account`), or \
                 the person grants one in the plugin's settings; account-not-granted"
            ),
        )),
    }
}
