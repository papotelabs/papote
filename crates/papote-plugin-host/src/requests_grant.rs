//! `grant.ask` as the host answers a runner (wiki: Permissions and approval levels › 5, step ③):
//! the plugin's code reached something its permissions do not list, and the runner holds the
//! access until the core says whether it goes on.
//!
//! In this order:
//! 1. **The plugin's lists.** What its Granted list covers goes on; what its Blocked list
//!    covers is refused, with no card, whatever the agent's level says.
//! 2. **The caller.** The runner relays the message it serves ([`RelayedRequest`]); only an
//!    agent's tool call can be asked ([`crate::callers`]). A timer, a view or a slot call is
//!    answered `unavailable`: the runner refuses as it always did, and the refusal is told.
//! 3. **The agent's approval level**, through the engine's pump on the shared
//!    [`GrantDesk`]. While it waits for the person the message's timeout is paused
//!    ([`Callers::hold`]).

use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::{Act, Decision};
use papote_core::plugin::browser::RelayedRequest;
use papote_core::plugin::grant_desk::{
    GRANT_ASK, GrantAnswer, GrantAsk, GrantAskAnswer, GrantAskParams,
};
use papote_core::plugin::names::PluginId;
use serde_json::Value;
use std::sync::{Arc, Weak};

use crate::callers::{Caller, Callers};
use crate::host::Inner;
use crate::requests::{Answer, Requests};

use crate::rpc_codes::{INVALID_PARAMS, REFUSED};

/// What a runner's `grant.ask` is answered with.
#[derive(Clone)]
pub(crate) struct GrantAccess {
    /// The host, for the plugin's grant and the desk, read at each request.
    pub inner: Weak<Inner>,
    /// Who each message the runner serves is for.
    pub callers: Callers,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
}

/// `requests` that also answers `grant.ask` from `access`.
pub(crate) fn with_grants(requests: Requests, access: GrantAccess) -> Requests {
    Arc::new(move |method, params| {
        if method == GRANT_ASK {
            let access = access.clone();
            return crate::requests::plain(answer(access, params));
        }
        requests(method, params)
    })
}

fn reply(answer: GrantAskAnswer) -> Answer {
    serde_json::to_value(answer).map_err(|e| (REFUSED, e.to_string()))
}

#[cfg(test)]
#[path = "requests_grant_tests.rs"]
mod tests;

/// Answers `grant.ask` with `params` (a [`RelayedRequest`] of [`GrantAskParams`]).
pub(crate) async fn answer(access: GrantAccess, params: Value) -> Answer {
    let relayed: RelayedRequest = serde_json::from_value(params).map_err(|e| {
        (
            INVALID_PARAMS,
            format!("{GRANT_ASK}: not a relayed request: {e}"),
        )
    })?;
    let GrantAskParams { item } = serde_json::from_value(relayed.params)
        .map_err(|e| (INVALID_PARAMS, format!("{GRANT_ASK}: {e}")))?;
    let act = Act::parse(&item).map_err(|e| (INVALID_PARAMS, format!("{GRANT_ASK}: {e}")))?;
    let Some(inner) = access.inner.upgrade() else {
        return Err((REFUSED, "the core is stopping".into()));
    };
    let Some(grant) = inner.widened_grant(&access.ws, access.plugin.as_str()) else {
        return Err((REFUSED, "the plugin is not added to this workspace".into()));
    };
    match grant.decide(&act) {
        Decision::Granted => return reply(GrantAskAnswer::Granted),
        Decision::Blocked => {
            return reply(GrantAskAnswer::Refused {
                message: format!("blocked by the person: {act}"),
            });
        }
        Decision::NotListed => {}
    }
    let Some(serving) = relayed.serving else {
        return reply(GrantAskAnswer::Unavailable);
    };
    let Some(Caller::Tool(conversation, _)) = access.callers.of(serving) else {
        return reply(GrantAskAnswer::Unavailable);
    };
    let desk = inner.grant_desk();
    // Held before the question is visible, so the call's clock never runs while it waits.
    let _held = access.callers.hold(serving);
    let asked = desk.ask(GrantAsk {
        workspace: access.ws.clone(),
        plugin: access.plugin.clone(),
        conversation,
        act,
    });
    let Ok(asked) = asked else {
        return reply(GrantAskAnswer::Unavailable);
    };
    match asked.await {
        GrantAnswer::Granted => reply(GrantAskAnswer::Granted),
        GrantAnswer::Refused(message) => reply(GrantAskAnswer::Refused { message }),
    }
}
