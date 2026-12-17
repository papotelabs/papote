//! `papote.request_permission` for an account (design: Connected accounts › 5.3, 5.6): the
//! request `account:<provider>` resolved to the one account connected, its standing and size
//! worked out with its scopes, and the gaps of a manifest's account requests.
//!
//! The agent never sees a token or starts a sign-in: an account that is not connected is the
//! person's to connect, in Settings.

use super::Engine;
use super::drive::Run;
use crate::accounts::{AccountStore, provider};
use crate::ids::WorkspaceSlug;
use crate::permission_items::account::standing_with_scopes;
use crate::permission_items::{Item, Kind, Permissions as ItemLists};
use crate::permission_outcome::{Gap, Outcome, outcome_at};
use crate::permission_tools::{Listed, PermissionRequest};
use crate::plugin::permissions::HostOs;
use std::sync::Arc;

/// Where the person connects an account.
const CONNECT_PLACE: &str = "Settings › Connected accounts";

impl Engine {
    /// Reads the person's connected accounts from `accounts`, so `papote.request_permission`
    /// resolves `account:<provider>` to the one connected and checks that a named account
    /// exists. Without it a request must name the account, unchecked.
    pub fn with_accounts(mut self, accounts: Arc<dyn AccountStore>) -> Self {
        self.accounts = Some(accounts);
        self
    }

    /// `request` with its account resolved: the request `account:<provider>` becomes the
    /// provider's one connected account, and a named one must be connected. Any other item is
    /// left as it is.
    ///
    /// # Errors
    /// The sentence for the agent: no account of the provider (the person connects one),
    /// several (name one), or the one named is not connected.
    pub(super) async fn resolve_account(
        &self,
        mut request: PermissionRequest,
    ) -> Result<PermissionRequest, String> {
        let Some((id, key)) = request.item.account_parts() else {
            return Ok(request);
        };
        let name = provider(id).map_or(id, |p| p.name);
        let Some(store) = &self.accounts else {
            return match key {
                Some(_) => Ok(request),
                None => Err(format!(
                    "Papote cannot list the connected accounts here: name the {name} account, \
                     `account:{id}/<account>`"
                )),
            };
        };
        let all = store.accounts().await.map_err(|e| e.to_string())?;
        let keys: Vec<&str> = all
            .iter()
            .filter(|a| a.provider.as_str() == id)
            .map(|a| a.key.as_str())
            .collect();
        let connected = || {
            keys.iter()
                .map(|k| format!("account:{id}/{k}"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match (key, keys.as_slice()) {
            (Some(k), _) if keys.contains(&k) => Ok(request),
            (_, []) => Err(format!(
                "no {name} account is connected in Papote. Only the person can connect one, in \
                 {CONNECT_PLACE}; ask them, then ask again."
            )),
            (Some(k), _) => Err(format!(
                "no {name} account {k} is connected; the connected ones are {}",
                connected()
            )),
            (None, [one]) => {
                request.item =
                    Item::with_kind(Kind::Account, &format!("{id}/{one}"), HostOs::current())
                        .map_err(|e| e.to_string())?;
                Ok(request)
            }
            (None, _) => Err(format!(
                "several {name} accounts are connected: ask again naming one of {}",
                connected()
            )),
        }
    }
}

/// What asking for the account `item` with `scopes` for `owner` comes to, against its lists
/// (`granted`, with their scopes, and `blocked`) at `run`'s level.
pub(super) fn account_outcome(
    run: &Run,
    owner: &str,
    item: &Item,
    scopes: &[String],
    granted: &[Listed],
    blocked: &[Item],
) -> Result<Outcome, String> {
    let lists = ItemLists {
        granted: granted.iter().map(|l| l.item.clone()).collect(),
        blocked: blocked.to_vec(),
    };
    let scopes_of = |i: &Item| {
        granted
            .iter()
            .find(|l| l.item == *i)
            .map(|l| l.scopes.clone())
            .unwrap_or_default()
    };
    let standing = standing_with_scopes(item, scopes, &lists, scopes_of);
    let size = run.sizes.size_of_account(item, scopes);
    outcome_at(owner, item, standing, size, &run.level).map_err(|e| e.to_string())
}

impl Engine {
    /// The account requests of `plugin`'s manifest (not `optional`) that its grant in `ws`
    /// does not cover with their scopes, each with what asking would come to.
    pub(super) async fn account_gaps(
        &self,
        run: &Run,
        ws: &WorkspaceSlug,
        plugin: &str,
        requests: &[(Item, Vec<String>)],
    ) -> Vec<Gap> {
        if requests.is_empty() {
            return Vec::new();
        }
        let Ok((granted, blocked)) = self.lists_of(ws, plugin).await else {
            return Vec::new();
        };
        requests
            .iter()
            .filter_map(|(item, scopes)| {
                match account_outcome(run, plugin, item, scopes, &granted, &blocked) {
                    Ok(Outcome::Granted) | Err(_) => None,
                    Ok(outcome) => Some(Gap {
                        item: item.clone(),
                        size: run.sizes.size_of_account(item, scopes),
                        outcome,
                        scopes: scopes.clone(),
                    }),
                }
            })
            .collect()
    }
}
