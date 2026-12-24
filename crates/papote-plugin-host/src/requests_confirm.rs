//! `confirm.ask` (wiki: Plugin runtime › Protocol; [`papote_core::plugin::confirm_ask`]),
//! answered for a native (power) plugin's backend and for a wasm plugin's runner by one set of
//! rules: the plugin asks the person for a go-ahead during one of its tool calls, and waits for
//! their answer.
//!
//! - **Which call.** As for `conversation.tags.set` ([`crate::requests_conversation`]): a
//!   runner relays the id of the message it serves ([`RelayedRequest`]); a native backend names
//!   it, `serving`, beside the params. The host accepts only an id of its own table of messages
//!   in flight to that process that is a conversation's tool call ([`Caller::Tool`]); anything
//!   else is `-32001` "no conversation is calling".
//! - **Once at a time per call.** A second `confirm.ask` while one of the same call waits is
//!   `-32001`.
//! - **The clock.** The call's timeout is paused ([`Callers::hold`]) from before the question is
//!   asked until it is answered, so the call resumes with the time it had left; the wait
//!   itself has no cap.
//! - **The answer** is the engine's, from the person's card: `{ decision, choice?, options?,
//!   reason? }` (`choice` the id picked on a card with `choices`, `options` the values of the
//!   end dialog that choice opened); a Stop or the call ending first answers `declined` /
//!   `stopped`.
//! - **Activity.** The ask and its outcome are logged (`interface: "confirm"`): the target (or
//!   the action) and the action, never the details.

use crate::callers::{Caller, Callers};
use crate::host::Inner;
use crate::requests::{Answer, Requests};
use crate::requests_secret::LogActivity;
use crate::rpc_codes::{INVALID_PARAMS, NO_METHOD, REFUSED};
use papote_core::ids::WorkspaceSlug;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::browser::RelayedRequest;
use papote_core::plugin::confirm_ask::{
    CONFIRM_ASK, CONFIRM_PREFIX, ConfirmAskAnswer, ConfirmAskDecision, ConfirmAskParams,
    ConfirmDesk, ConfirmRefusal, PluginConfirmAsk,
};
use papote_core::plugin::names::PluginId;
use serde_json::Value;
use std::collections::HashSet;
use std::sync::{Arc, Mutex, Weak};

/// The engine's desk now: the one the server bound ([`crate::Host::set_confirm_desk`]).
pub(crate) type DeskNow = Arc<dyn Fn() -> Arc<ConfirmDesk> + Send + Sync>;

/// What answers one process's `confirm.ask`: its plugin and workspace fixed when made, so it can
/// only ever ask as itself.
#[derive(Clone)]
pub(crate) struct ConfirmAccess {
    /// The engine's desk, read at each request.
    pub desk: DeskNow,
    /// Who each message the process serves is for.
    pub callers: Callers,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
    /// Its name, from its manifest, for the card.
    pub plugin_name: String,
    /// Where each ask and outcome is logged.
    pub log: LogActivity,
    /// The messages (tool calls) whose `confirm.ask` waits now.
    pub asking: Arc<Mutex<HashSet<u64>>>,
}

/// `requests` that also answers the `confirm.*` family from `access`; `relayed` for a runner's
/// requests ([`RelayedRequest`]), else a native backend's (`serving` beside the params).
pub(crate) fn with_confirms(requests: Requests, access: ConfirmAccess, relayed: bool) -> Requests {
    Arc::new(move |method, params| {
        if !method.starts_with(CONFIRM_PREFIX) {
            return requests(method, params);
        }
        let access = access.clone();
        crate::requests::plain(async move {
            if method != CONFIRM_ASK {
                return Err((NO_METHOD, format!("the core answers no {method:?}")));
            }
            let (serving, params) = if relayed {
                relayed_params(&method, params)?
            } else {
                native_params(&method, params)?
            };
            answer(access, serving, params).await
        })
    })
}

/// The key of a native backend's params naming the message it serves.
const SERVING: &str = "serving";

/// A native backend's params: the id of the message it serves (`serving`), taken out.
pub(crate) fn native_params(
    method: &str,
    mut params: Value,
) -> Result<(Option<u64>, Value), (i64, String)> {
    let serving = match params.as_object_mut().and_then(|p| p.remove(SERVING)) {
        None | Some(Value::Null) => None,
        Some(id) => Some(id.as_u64().ok_or_else(|| {
            (
                INVALID_PARAMS,
                format!("{method}: `serving` must be the id of the tools/call being answered"),
            )
        })?),
    };
    Ok((serving, params))
}

/// A runner's params ([`RelayedRequest`]): the id of the message it serves, and the plugin's.
pub(crate) fn relayed_params(
    method: &str,
    params: Value,
) -> Result<(Option<u64>, Value), (i64, String)> {
    let relayed: RelayedRequest = serde_json::from_value(params).map_err(|e| {
        (
            INVALID_PARAMS,
            format!("{method}: not a relayed request: {e}"),
        )
    })?;
    Ok((relayed.serving, relayed.params))
}

fn refused(access: &ConfirmAccess, target: &str, refusal: &ConfirmRefusal) -> (i64, String) {
    let (code, outcome) = match refusal {
        ConfirmRefusal::Invalid(_) => (INVALID_PARAMS, ActivityOutcome::Refused),
        ConfirmRefusal::Unavailable(_) => (REFUSED, ActivityOutcome::Failed),
        _ => (REFUSED, ActivityOutcome::Refused),
    };
    log(access, target, outcome, refusal.to_string());
    (code, refusal.to_string())
}

/// Forgets the call's ask when dropped: answered, refused, or its request dropped.
struct Asking<'a> {
    set: &'a Mutex<HashSet<u64>>,
    id: u64,
}

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.set
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(&self.id);
    }
}

/// Answers a [`CONFIRM_ASK`] made serving `serving`.
async fn answer(access: ConfirmAccess, serving: Option<u64>, params: Value) -> Answer {
    let answer = ask(access, serving, params).await?;
    serde_json::to_value(answer).map_err(|e| (REFUSED, e.to_string()))
}

/// Puts a card of `params` to the person for the tool call `serving` and waits for their
/// answer: what [`CONFIRM_ASK`] does, also used by the host for a card of its own (the Browser's
/// `request_access`).
pub(crate) async fn ask(
    access: ConfirmAccess,
    serving: Option<u64>,
    params: Value,
) -> Result<ConfirmAskAnswer, (i64, String)> {
    let caller = serving.and_then(|id| Some((id, access.callers.of(id)?)));
    let Some((serving, Caller::Tool(conversation, _))) = caller else {
        return Err(refused(
            &access,
            "no conversation",
            &ConfirmRefusal::NoCaller,
        ));
    };
    let params = ConfirmAskParams::parse(&params)
        .map_err(|e| refused(&access, &conversation.to_string(), &e))?;
    let target = params
        .target
        .clone()
        .unwrap_or_else(|| params.action.clone());
    let fresh = access
        .asking
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .insert(serving);
    if !fresh {
        return Err(refused(&access, &target, &ConfirmRefusal::AlreadyAsking));
    }
    let _asking = Asking {
        set: &access.asking,
        id: serving,
    };
    // Held before the card can show, so the call's clock never runs while the person reads it.
    let _held = access.callers.hold(serving);
    let desk = (access.desk)();
    let action = params.action.clone();
    let question = PluginConfirmAsk {
        workspace: access.ws.clone(),
        plugin: access.plugin.clone(),
        plugin_name: access.plugin_name.clone(),
        conversation,
        params,
    };
    let asked = desk.ask(question).map_err(|e| {
        refused(
            &access,
            &target,
            &ConfirmRefusal::Unavailable(e.to_string()),
        )
    })?;
    log(
        &access,
        &target,
        ActivityOutcome::Allowed,
        format!("asked the person: {action}"),
    );
    let answer = asked.await;
    // An unattended run: nobody was asked, and the plugin is told so rather than "declined".
    if answer.unattended {
        return Err(refused(&access, &target, &ConfirmRefusal::Unattended));
    }
    logged_outcome(&access, &target, &action, &answer);
    Ok(answer)
}

fn logged_outcome(access: &ConfirmAccess, target: &str, action: &str, answer: &ConfirmAskAnswer) {
    let (outcome, reason) = match answer.decision {
        ConfirmAskDecision::Confirmed => {
            let picked = answer
                .choice
                .as_deref()
                .map(|c| format!(" ({c})"))
                .unwrap_or_default();
            (
                ActivityOutcome::Allowed,
                format!("confirmed by the person: {action}{picked}"),
            )
        }
        ConfirmAskDecision::Declined => {
            let why = answer.reason.as_deref().unwrap_or("no reason given");
            (
                ActivityOutcome::Refused,
                format!("declined ({why}): {action}"),
            )
        }
    };
    log(access, target, outcome, reason);
}

fn log(access: &ConfirmAccess, target: &str, outcome: ActivityOutcome, reason: String) {
    let activity = Activity::one(
        access.ws.clone(),
        &access.plugin,
        ActivityInterface::Confirm,
        target.to_owned(),
        outcome,
        0,
        Some(reason),
    );
    (access.log)(activity);
}

impl Inner {
    /// What answers the `confirm.ask` of a process of `plugin` (named `name`) in `ws` whose
    /// messages' callers are `callers`: the desk the server bound, read at each request, and
    /// Activity through the host's sink.
    pub(crate) fn confirm_access(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        name: &str,
        callers: &Callers,
    ) -> ConfirmAccess {
        let me: Weak<Inner> = self.me.clone();
        let sink = self.sink.clone();
        ConfirmAccess {
            desk: Arc::new(move || match me.upgrade() {
                Some(inner) => inner.confirm_desk(),
                None => Arc::default(),
            }),
            callers: callers.clone(),
            ws: ws.clone(),
            plugin: plugin.clone(),
            plugin_name: name.to_owned(),
            log: Arc::new(move |activity| sink.plugin_activity(activity)),
            asking: Arc::default(),
        }
    }
}

#[cfg(test)]
#[path = "requests_confirm_tests.rs"]
mod tests;
