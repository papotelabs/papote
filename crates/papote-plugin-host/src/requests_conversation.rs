//! The `conversation.*` requests (wiki: Plugin runtime › Protocol), answered for a native
//! (power) plugin's backend and for a wasm plugin's runner by one set of rules, through the
//! core's [`PluginConversations`] ([`papote_core::plugin::conversation_tags`]):
//! - `conversation.tags.set { add?, remove? }` → `{ tags }`: the tags, in the plugin's own
//!   namespace (`<plugin id>:<tag>`), of the conversation whose `tools/call` the process is
//!   serving, which the host reads from its table of callers ([`crate::callers`]) by the id of
//!   that message, never from what the params name. Refused `-32001` "no conversation is
//!   calling" for any other message (a view's handler call, a timer's tick, an id not in flight)
//!   and past the 12-tag cap; `-32602` for bad params. Each change and refusal is logged in
//!   Activity (`interface: "conversation"`, the conversation's id as target).
//! - `conversation.find { tag }` → `{ conversations: [{ id, title }] }`: the conversations of
//!   the plugin's workspace carrying its tag, newest first, at most 200; from any message.
//! - `conversation.propose { agent, task, title?, workingFolder? }` → `{ conversation }`: a new
//!   conversation of the plugin's workspace with the task unsent
//!   ([`papote_core::plugin::plugin_asks`]); from any message, `serving` ignored. `-32602` for
//!   bad params or an agent the workspace lacks, `-32001` for a folder outside the workspace
//!   folder and past ten a minute. Each is logged in Activity (`interface: "conversation"`).
//!
//! **Which message.** A runner relays the plugin's params with the id of the message it serves
//! ([`RelayedRequest`]), as for `browser.*`. A native backend serves several messages at once, so
//! it says which: `serving`, the JSON-RPC id of the `tools/call` it is answering, beside the
//! params (`{ "serving": 7, "add": ["issue-12"] }`). The host only accepts an id of its own
//! table of messages in flight to that process, so a backend can name no conversation but one
//! whose call it is serving.

use crate::callers::{Caller, Callers};
use crate::host::Inner;
use crate::requests::Answer;
use crate::requests_secret::LogActivity;
use crate::rpc_codes::{INVALID_PARAMS, NO_METHOD, REFUSED};
use papote_core::ids::{ConversationId, WorkspaceSlug};
use papote_core::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use papote_core::plugin::browser::RelayedRequest;
use papote_core::plugin::conversation_tags::{
    FIND, PluginConversations, TAGS_SET, TagChange, TagRefusal, find_param,
};
use papote_core::plugin::names::PluginId;
use papote_core::plugin::plugin_asks::{AskRefusal, PROPOSE, Proposal, propose_activity};
use serde_json::{Value, json};
use std::sync::{Arc, Weak};

/// The core's answerer now: the one the server bound ([`crate::Host::set_conversations`]).
pub(crate) type ConversationsNow = Arc<dyn Fn() -> Arc<dyn PluginConversations> + Send + Sync>;

/// What answers one process's `conversation.*`: its plugin and workspace fixed when made, so
/// it can only ever act as itself.
#[derive(Clone)]
pub(crate) struct ConversationAccess {
    /// The core's answerer, read at each request.
    pub conversations: ConversationsNow,
    /// Who each message the process serves is for.
    pub callers: Callers,
    /// Its workspace.
    pub ws: WorkspaceSlug,
    /// Its plugin.
    pub plugin: PluginId,
    /// Where each tag change is logged.
    pub log: LogActivity,
}

impl ConversationAccess {
    /// For `plugin` in `ws`: no conversations, no callers, nothing logged; for the tests of
    /// the other requests.
    #[cfg(test)]
    pub(crate) fn refusing(ws: WorkspaceSlug, plugin: PluginId) -> Self {
        Self {
            conversations: Arc::new(|| {
                Arc::new(papote_core::plugin::conversation_tags::NoConversations)
            }),
            callers: Callers::default(),
            ws,
            plugin,
            log: Arc::new(|_| {}),
        }
    }
}

/// The key of a native backend's params naming the message it serves.
const SERVING: &str = "serving";

/// A native backend's request: `params` with `serving` taken out.
pub(crate) async fn native(
    access: ConversationAccess,
    method: String,
    mut params: Value,
) -> Answer {
    let serving = match params.as_object_mut().and_then(|p| p.remove(SERVING)) {
        None | Some(Value::Null) => None,
        Some(id) => Some(id.as_u64().ok_or_else(|| {
            (
                INVALID_PARAMS,
                format!("{method}: `serving` must be the id of the tools/call being answered"),
            )
        })?),
    };
    answer(access, &method, serving, params).await
}

/// A runner's request: a [`RelayedRequest`].
pub(crate) async fn relayed(access: ConversationAccess, method: String, params: Value) -> Answer {
    let relayed: RelayedRequest = serde_json::from_value(params).map_err(|e| {
        (
            INVALID_PARAMS,
            format!("{method}: not a relayed request: {e}"),
        )
    })?;
    answer(access, &method, relayed.serving, relayed.params).await
}

/// A refused ask's code and words: `-32602` for bad params, else `-32001`.
fn asked(refusal: &AskRefusal) -> (i64, String) {
    let code = if refusal.is_invalid() {
        INVALID_PARAMS
    } else {
        REFUSED
    };
    (code, refusal.to_string())
}

fn refused(refusal: &TagRefusal) -> (i64, String) {
    let code = if refusal.is_invalid() {
        INVALID_PARAMS
    } else {
        REFUSED
    };
    (code, refusal.to_string())
}

async fn answer(
    access: ConversationAccess,
    method: &str,
    serving: Option<u64>,
    params: Value,
) -> Answer {
    let port = (access.conversations)();
    match method {
        TAGS_SET => {
            let caller = serving.and_then(|id| access.callers.of(id));
            let Some(Caller::Tool(conversation, _)) = caller else {
                log(&access, None, Err(&TagRefusal::NoCaller), None);
                return Err(refused(&TagRefusal::NoCaller));
            };
            let change = TagChange::parse(&params).map_err(|e| refused(&e))?;
            let (ws, plugin) = (&access.ws, &access.plugin);
            let after = port.change_tags(ws, &conversation, plugin, &change).await;
            log(
                &access,
                Some(&conversation),
                after.as_ref().map(|_| ()),
                Some(&change),
            );
            let tags = after.map_err(|e| refused(&e))?;
            Ok(json!({ "tags": tags }))
        }
        FIND => {
            let tag = find_param(&params).map_err(|e| refused(&e))?;
            let found = port
                .find_tagged(&access.ws, &access.plugin, &tag)
                .await
                .map_err(|e| refused(&e))?;
            Ok(json!({ "conversations": found }))
        }
        PROPOSE => {
            let agent = params
                .get("agent")
                .and_then(Value::as_str)
                .map(str::to_owned);
            let made = match Proposal::parse(&params) {
                Ok(proposal) => {
                    let title = proposal.title.clone().unwrap_or_else(|| {
                        let first = proposal.task.lines().next().unwrap_or_default();
                        first.chars().take(60).collect()
                    });
                    let ws = &access.ws;
                    let made = port.propose(ws, &access.plugin, &proposal).await;
                    made.map(|id| (id, title))
                }
                Err(e) => Err(e),
            };
            let logged = propose_activity(&access.ws, &access.plugin, agent.as_deref(), &made);
            (access.log)(logged);
            let (id, _) = made.map_err(|e| asked(&e))?;
            Ok(json!({ "conversation": id }))
        }
        _ => Err((NO_METHOD, format!("the core answers no {method:?}"))),
    }
}

/// Logs a `conversation.tags.set` in Activity: what `change` added and removed, or why it was
/// refused. A change that removed only what was not there is still logged, as asked.
fn log(
    access: &ConversationAccess,
    conversation: Option<&ConversationId>,
    outcome: Result<(), &TagRefusal>,
    change: Option<&TagChange>,
) {
    let (outcome, reason) = match outcome {
        Ok(()) => (ActivityOutcome::Allowed, change.map(described)),
        Err(e @ TagRefusal::Unavailable(_)) => (ActivityOutcome::Failed, Some(e.to_string())),
        Err(e) => (ActivityOutcome::Refused, Some(e.to_string())),
    };
    let target = conversation.map_or_else(|| "no conversation".to_owned(), ToString::to_string);
    let activity = Activity::one(
        access.ws.clone(),
        &access.plugin,
        ActivityInterface::Conversation,
        target,
        outcome,
        0,
        reason,
    );
    (access.log)(activity);
}

/// `added a, b; removed c`, the tags as the plugin named them.
fn described(change: &TagChange) -> String {
    let mut parts = Vec::new();
    if !change.add.is_empty() {
        parts.push(format!("added {}", change.add.join(", ")));
    }
    if !change.remove.is_empty() {
        parts.push(format!("removed {}", change.remove.join(", ")));
    }
    if parts.is_empty() {
        "no change".to_owned()
    } else {
        parts.join("; ")
    }
}

impl Inner {
    /// What answers the `conversation.*` of a process of `plugin` in `ws` whose messages'
    /// callers are `callers`: the answerer the server bound, read at each request, and Activity
    /// through the host's sink.
    pub(crate) fn conversation_access(
        &self,
        ws: &WorkspaceSlug,
        plugin: &PluginId,
        callers: &Callers,
    ) -> ConversationAccess {
        let me: Weak<Inner> = self.me.clone();
        let sink = self.sink.clone();
        ConversationAccess {
            conversations: Arc::new(move || match me.upgrade() {
                Some(inner) => inner.conversations(),
                None => Arc::new(papote_core::plugin::conversation_tags::NoConversations),
            }),
            callers: callers.clone(),
            ws: ws.clone(),
            plugin: plugin.clone(),
            log: Arc::new(move |activity| sink.plugin_activity(activity)),
        }
    }
}

#[cfg(test)]
#[path = "requests_conversation_tests.rs"]
mod tests;
