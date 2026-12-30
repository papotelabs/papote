//! The `conversation.meta.*` requests (wiki: Plugin runtime › Protocol), answered with the
//! rules of `conversation.tags.set` ([`crate::requests_conversation`]) through the core's
//! [`PluginConversations`]:
//! - `conversation.meta.set { item, conversation? }` → `{ items }`: sets the plugin's item
//!   (replacing the one with its key) on the conversation whose `tools/call` the process is
//!   serving, which the host reads from its table of callers by the `serving` id, never from the
//!   params; or, while the core's `<handler>.end` of an end action runs ([`Caller::Ending`]), the
//!   conversation whose End the person pressed. A `conversation` names another one instead, only when the plugin already attached
//!   an item to it (a state refreshed later, from a timer or a view's call): else `-32001`. The
//!   owner of the item is the plugin asking, whatever it sent (an item with a `plugin` is
//!   `-32602`); each action's `command` must be a `shell.command` the plugin's manifest declares,
//!   else `-32602`; past the caps `-32001`.
//! - `conversation.meta.remove { key, conversation? }` → `{ items }`: removes the plugin's item
//!   with that key, on the same conversation as `set`.
//! - `conversation.meta.list { kind?, state? }` → `{ items: [{ conversation, item }] }`: the
//!   plugin's own items on the workspace's conversations, from any message.
//!
//! No grant is asked, as for tags: an item is in the plugin's own namespace, shown with its name,
//! and no plugin can read or touch another's. Each `set` and `remove` is logged in Activity
//! (`interface: "conversation"`, the conversation as target, `no conversation` when none is
//! known), a refusal too, bad params and a missing caller included; the item's text, url and
//! data are not (a bad param's refusal is logged as `invalid params`).

use crate::callers::Caller;
use crate::requests::Answer;
use crate::requests_conversation::ConversationAccess;
use crate::rpc_codes::{INVALID_PARAMS, NO_METHOD, REFUSED};
use papote_core::conversation_meta::{
    LIST, ListParams, MetaChange, MetaInput, MetaItem, MetaRefusal, REMOVE, RemoveParams, SET,
    SetParams,
};
use papote_core::ids::ConversationId;
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::conversation_tags::PluginConversations;
use serde_json::{Value, json};
use std::sync::Arc;

fn refused(refusal: &MetaRefusal) -> (i64, String) {
    let code = if refusal.is_invalid() {
        INVALID_PARAMS
    } else {
        REFUSED
    };
    (code, refusal.to_string())
}

/// The conversation a request is for, and whether the plugin named it itself (so it must
/// already carry one of its items): the one whose tool call is served, else the one named.
fn target(
    access: &ConversationAccess,
    serving: Option<u64>,
    named: Option<ConversationId>,
) -> Result<(ConversationId, bool), MetaRefusal> {
    let calling = match serving.and_then(|id| access.callers.of(id)) {
        // A tool call's conversation, or the one whose End the person pressed: the host's own
        // record of the call being served, never a param.
        Some(Caller::Tool(conversation, _) | Caller::Ending(conversation)) => Some(conversation),
        _ => None,
    };
    match (named, calling) {
        (Some(named), Some(calling)) if named == calling => Ok((calling, false)),
        (Some(named), _) => Ok((named, true)),
        (None, Some(calling)) => Ok((calling, false)),
        (None, None) => Err(MetaRefusal::NoCaller),
    }
}

/// A `set` or `remove` ready for the core: its conversation and whether the plugin named it
/// ([`target`]), the change, and how Activity says it.
struct Prepared {
    at: (ConversationId, bool),
    change: MetaChange,
    what: String,
}

/// A `set` or `remove` refused before the core: the conversation it named, if any, and why.
type Early = (Option<ConversationId>, MetaRefusal);

/// Why Activity says a request was refused. Not a bad param's message: one that quotes what
/// the plugin sent (a parse error) could carry the item's text, url or data.
fn logged_reason(refusal: &MetaRefusal) -> String {
    if refusal.is_invalid() {
        "invalid params".to_owned()
    } else {
        refusal.to_string()
    }
}

/// The change `prepared` made through the core, logged in Activity whatever the outcome: a
/// refusal before the core too, with the conversation it named as target (else
/// `no conversation`).
async fn change(
    access: &ConversationAccess,
    port: &dyn PluginConversations,
    prepared: Result<Prepared, Early>,
) -> Answer {
    let (conversation, made) = match prepared {
        Ok(Prepared {
            at: (conversation, owned),
            change,
            what,
        }) => {
            let made = port
                .change_meta(&access.ws, &conversation, &access.plugin, &change, owned)
                .await;
            (Some(conversation), made.map(|items| (items, what)))
        }
        Err((named, refusal)) => (named, Err(refusal)),
    };
    let (outcome, reason) = match &made {
        Ok((_, what)) => (ActivityOutcome::Allowed, what.clone()),
        Err(e @ MetaRefusal::Unavailable(_)) => (ActivityOutcome::Failed, e.to_string()),
        Err(e) => (ActivityOutcome::Refused, logged_reason(e)),
    };
    let target = conversation
        .as_ref()
        .map_or_else(|| "no conversation".to_owned(), ToString::to_string);
    (access.log)(Activity::one(
        access.ws.clone(),
        &access.plugin,
        ActivityInterface::Conversation,
        target,
        outcome,
        0,
        Some(reason),
    ));
    let (items, _) = made.map_err(|e| refused(&e))?;
    Ok(json!({ "items": items }))
}

/// A `conversation.meta.set` checked and aimed, or why not.
fn prepare_set(
    access: &ConversationAccess,
    serving: Option<u64>,
    params: &Value,
) -> Result<Prepared, Early> {
    let SetParams { item, conversation } = SetParams::parse(params).map_err(|e| (None, e))?;
    let early = |e| (conversation.clone(), e);
    let item = MetaInput::into_item(item, &access.plugin).map_err(early)?;
    check_commands(access, &item).map_err(early)?;
    let at = target(access, serving, conversation.clone()).map_err(early)?;
    Ok(Prepared {
        what: format!("set {} {}", item.kind, item.key),
        at,
        change: MetaChange::Set(item),
    })
}

/// A `conversation.meta.remove` aimed, or why not.
fn prepare_remove(
    access: &ConversationAccess,
    serving: Option<u64>,
    params: &Value,
) -> Result<Prepared, Early> {
    let RemoveParams { key, conversation } = RemoveParams::parse(params).map_err(|e| (None, e))?;
    let at = target(access, serving, conversation.clone()).map_err(|e| (conversation, e))?;
    Ok(Prepared {
        what: format!("removed {key}"),
        at,
        change: MetaChange::Remove(key),
    })
}

/// Refuses an action whose command the plugin's manifest does not declare.
fn check_commands(access: &ConversationAccess, item: &MetaItem) -> Result<(), MetaRefusal> {
    let declared = (access.commands)();
    match item.actions.iter().find(|a| !declared.contains(&a.command)) {
        Some(action) => Err(MetaRefusal::Invalid(format!(
            "action {:?}: {:?} is not a shell.command of plugin {}",
            action.id, action.command, access.plugin
        ))),
        None => Ok(()),
    }
}

#[cfg(test)]
#[path = "requests_conversation_meta_tests.rs"]
mod tests;

/// Answers `method`, one of the `conversation.meta.*` requests.
pub(crate) async fn answer(
    access: &ConversationAccess,
    port: Arc<dyn PluginConversations>,
    method: &str,
    serving: Option<u64>,
    params: &Value,
) -> Answer {
    match method {
        SET => change(access, port.as_ref(), prepare_set(access, serving, params)).await,
        REMOVE => {
            change(
                access,
                port.as_ref(),
                prepare_remove(access, serving, params),
            )
            .await
        }
        LIST => {
            let query = ListParams::parse(params).map_err(|e| refused(&e))?;
            let items = port
                .list_meta(&access.ws, &access.plugin, &query)
                .await
                .map_err(|e| refused(&e))?;
            Ok(json!({ "items": items }))
        }
        _ => Err((NO_METHOD, format!("the core answers no {method:?}"))),
    }
}
