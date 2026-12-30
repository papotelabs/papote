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
//! - `conversation.list { states?, tag?, since?, limit? }` →
//!   [`papote_core::plugin::conversation_list::ConversationList`]: the
//!   conversations of the plugin's workspace, never their content
//!   ([`papote_core::plugin::conversation_list`]); from any message. Only for a plugin whose
//!   grant, read at each request, holds `permissions.host: ["conversations.read"]`: else
//!   `-32001`, logged in Activity (an answered list is not: a dashboard lists at each change).
//!   `-32602` for bad params. After the workspace's list changes, the plugin's views hear
//!   `conversations.changed` ([`crate::Host::conversations_changed`]).
//! - `conversation.event { kind, summary, target?, data?, conversation? }` → `{ recorded }`: the
//!   plugin reports an event of its own, written in Activity as the interface `event`
//!   ([`crate::requests_event`]).
//!
//! - `conversation.meta.set`, `.remove` and `.list`: the plugin's items on conversations, in
//!   [`crate::requests_conversation_meta`].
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
use papote_core::plugin::activity_event::{EVENT, EventLimiter};
use papote_core::plugin::browser::RelayedRequest;
use papote_core::plugin::conversation_list::{CHANGED_EVENT, ConversationQuery, LIST};
use papote_core::plugin::conversation_tags::{
    FIND, PluginConversations, TAGS_SET, TagChange, TagRefusal, find_param,
};
use papote_core::plugin::event::PluginEvent;
use papote_core::plugin::host::HostCapability;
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
    /// Whether its grant holds `conversations.read` now, for `conversation.list`.
    pub list_granted: crate::requests_browser::Granted,
    /// The ids of the `shell.command`s its manifest declares now, for the actions of the items
    /// it attaches (`conversation.meta.set`).
    pub commands: Arc<dyn Fn() -> Vec<String> + Send + Sync>,
    /// How many events each plugin reported lately, for `conversation.event` (the host's, shared
    /// by all its processes).
    pub events: Arc<EventLimiter>,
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
            list_granted: Arc::new(|| false),
            commands: Arc::new(Vec::new),
            events: Arc::default(),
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
        LIST => list(&access, port, &params).await,
        m if m.starts_with(papote_core::conversation_meta::META_PREFIX) => {
            crate::requests_conversation_meta::answer(&access, port, m, serving, &params).await
        }
        EVENT => crate::requests_event::report(&access, serving, params),
        _ => Err((NO_METHOD, format!("the core answers no {method:?}"))),
    }
}

/// `conversation.list`, once the grant is seen to hold `conversations.read`: a refusal is
/// logged in Activity, an answer is not.
async fn list(
    access: &ConversationAccess,
    port: Arc<dyn PluginConversations>,
    params: &Value,
) -> Answer {
    if !(access.list_granted)() {
        let plugin = &access.plugin;
        (access.log)(Activity::one(
            access.ws.clone(),
            plugin,
            ActivityInterface::Conversation,
            LIST.to_owned(),
            ActivityOutcome::Refused,
            0,
            Some("not granted conversations.read".to_owned()),
        ));
        return Err((
            REFUSED,
            format!(
                "{LIST}: plugin {plugin} is not granted the workspace's conversations \
                 (permissions.host: [\"conversations.read\"])"
            ),
        ));
    }
    let query = ConversationQuery::parse(params).map_err(|e| refused(&e))?;
    let listed = port
        .list_conversations(&access.ws, &query)
        .await
        .map_err(|e| refused(&e))?;
    serde_json::to_value(listed).map_err(|e| (REFUSED, e.to_string()))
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
            list_granted: crate::requests_browser::holds(
                self.me.clone(),
                ws.clone(),
                plugin.clone(),
                HostCapability::ConversationsRead,
            ),
            commands: {
                let (me, ws, plugin) = (self.me.clone(), ws.clone(), plugin.clone());
                Arc::new(move || {
                    let slot = me
                        .upgrade()
                        .and_then(|inner| inner.slot(&ws, plugin.as_str()).ok());
                    slot.map_or_else(Vec::new, |slot| {
                        let commands = &slot.manifest.contribute.commands;
                        commands.iter().map(|c| c.id.clone()).collect()
                    })
                })
            },
            events: self.event_limiter.clone(),
        }
    }
}

impl crate::Host {
    /// Tells the views of each plugin of `ws` whose grant (widened by what is lent) holds
    /// `conversations.read` that the workspace's conversations changed: the `view.event`
    /// [`CHANGED_EVENT`], data `null`, which a view hears as `ctx.on("event")` and answers by
    /// listing again. Nothing is said of what changed, so a plugin without the grant learns
    /// nothing, and one with it learns no more than `conversation.list` answers. The server
    /// calls it, coalesced, after each change of the workspace's list.
    pub fn conversations_changed(&self, ws: &WorkspaceSlug) {
        let plugins: Vec<PluginId> = {
            let added = crate::host::lock(&self.inner.added);
            added
                .get(ws)
                .map(|grants| grants.iter().map(|g| g.plugin.clone()).collect())
                .unwrap_or_default()
        };
        for plugin in plugins {
            let granted = self
                .inner
                .widened_grant(ws, plugin.as_str())
                .is_some_and(|g| {
                    g.permissions
                        .host
                        .contains(&HostCapability::ConversationsRead)
                });
            if granted {
                self.inner.sink.plugin_event(PluginEvent {
                    workspace: ws.clone(),
                    plugin,
                    name: CHANGED_EVENT.to_owned(),
                    data: Value::Null,
                });
            }
        }
    }
}

#[cfg(test)]
#[path = "requests_conversation_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "requests_conversation_list_tests.rs"]
mod list_tests;
