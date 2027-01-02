//! What the engine writes in Activity about agents and the person ([`crate::plugin::activity_kinds`]):
//! each tool call of an agent, each card an agent raises and each call of another agent, and the
//! person's answers to cards, messages, stops, closes and reopenings. One entry per act, never
//! per streamed chunk, written through the gateway's activity sink as the model and link entries
//! are; a conversation outside a workspace, or an engine without the sink, logs nothing.
//!
//! Never the arguments, the result or the text the person typed.

use super::Engine;
use super::drive::Run;
use super::tools::{ToolStep, plugin_tool};
use crate::call_agent::CALL_AGENT;
use crate::card::{Card, CardBody};
use crate::conversation::{Conversation, ConversationState, SettingsPatch};
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::plugin::activity::{Activity, ActivityInterface, ActivityOutcome};
use crate::plugin::activity_kinds::{self as kinds, CoreRecord};
use crate::plugin::names::GrantOwner;
use serde_json::{Value, json};

/// The longest line of an error kept as a call's `reason`, in characters.
const REASON_CHARS: usize = 300;

/// How a finished tool call is told in Activity: `allowed`, `refused` (by the approval level, the
/// sandbox or the person: the texts that say so), or `failed`, with the first line of the error
/// as its reason.
pub(super) fn tool_outcome(is_error: bool, content: &str) -> (ActivityOutcome, Option<String>) {
    if !is_error {
        return (ActivityOutcome::Allowed, None);
    }
    let reason: String = content
        .lines()
        .next()
        .unwrap_or_default()
        .chars()
        .take(REASON_CHARS)
        .collect();
    let refused = ["refused by", "The person declined"]
        .iter()
        .any(|start| content.starts_with(start));
    let outcome = if refused {
        ActivityOutcome::Refused
    } else {
        ActivityOutcome::Failed
    };
    (outcome, Some(reason))
}

/// The kind of the request an agent's call of `tool` raised by showing `card`.
pub(super) fn request_kind(tool: &str, card: &Card) -> &'static str {
    match tool {
        crate::ask::ASK => kinds::REQUEST_ASK,
        crate::confirm::CONFIRM => kinds::REQUEST_CONFIRM,
        crate::permission_tools::REQUEST_PERMISSION => kinds::REQUEST_PERMISSION,
        crate::request_tool::REQUEST_TOOL => kinds::REQUEST_TOOL,
        crate::propose::PROPOSE_PLUGIN => kinds::REQUEST_PLUGIN,
        crate::link_mcp::LINK_MCP => kinds::REQUEST_LINK,
        crate::learn::PROPOSE_LESSON => kinds::REQUEST_LESSON,
        // A call held on the approval level's card: the person's go-ahead for that tool.
        _ if matches!(card.body, CardBody::Confirmation(_)) => kinds::REQUEST_GATE,
        _ => kinds::REQUEST_CARD,
    }
}

/// The mode of a `papote.call_agent` call whose input is `input` and the agent it names, when
/// both are there and the mode is one the tool has.
fn agent_call_of(input: &Value) -> Option<(&'static str, String)> {
    let mode = match input.get("mode")?.as_str()? {
        "nested" => "nested",
        "handoff" => "handoff",
        "new" => "new",
        "start" => "start",
        _ => return None,
    };
    let agent: String = input.get("agent")?.as_str()?.chars().take(100).collect();
    Some((mode, agent))
}

impl Engine {
    /// Writes `entry` through the gateway's activity sink, which takes every entry.
    pub(super) fn log_activity(&self, entry: Activity) {
        // Nothing about a secret conversation is written, whoever asks.
        let secret = entry.conversation.as_deref().is_some_and(|id| {
            ConversationId::parse(id).is_ok_and(|id| self.ports.store.is_secret(&id))
        });
        if secret {
            return;
        }
        self.gateway.log_grant(&[entry]);
    }

    /// The card `step` shows for the person, as the agent's request: kind, the tool that raised
    /// it, and what the card is. Nothing for a step that raises no card.
    pub(super) fn log_request(&self, run: &Run, tool: &str, step: &ToolStep) {
        let (Some(ws), ToolStep::Show(card)) = (&run.conv.workspace, step) else {
            return;
        };
        let entry = CoreRecord::new(
            ws.clone(),
            ActivityInterface::Request,
            request_kind(tool, card),
            tool,
        )
        .by(owner_of(tool))
        .in_conversation(&run.conv.id)
        .with_data(json!({ "tool": tool, "card": card.kind(), "agent": run.choice.agent }))
        .build();
        self.log_activity(entry);
    }

    /// The entry of an agent's finished tool call `tool`: the tool, the outcome and the reason
    /// of a failure; and for `papote.call_agent`, the call of the agent by its mode. An MCP
    /// link's call that went out is the link's own entry ([`super::link_call`]): not doubled.
    pub(super) fn log_tool_call(
        &self,
        run: &Run,
        (tool, input): (&str, &Value),
        (is_error, content): (bool, &str),
        link: bool,
    ) {
        let Some(ws) = &run.conv.workspace else {
            return;
        };
        let (outcome, reason) = tool_outcome(is_error, content);
        if !link {
            let entry =
                CoreRecord::new(ws.clone(), ActivityInterface::Tool, kinds::TOOL_CALL, tool)
                    .by(owner_of(tool))
                    .ended(outcome, reason.clone())
                    .in_conversation(&run.conv.id)
                    .with_data(json!({ "agent": run.choice.agent, "nested": run.turn.is_nested() }))
                    .build();
            self.log_activity(entry);
        }
        if tool == CALL_AGENT
            && let Some((mode, agent)) = agent_call_of(input)
        {
            let kind = format!("{}.{mode}", kinds::REQUEST_AGENT);
            let entry = CoreRecord::new(ws.clone(), ActivityInterface::Request, kind, &agent)
                .ended(outcome, reason)
                .in_conversation(&run.conv.id)
                .with_data(json!({ "mode": mode, "agent": agent, "from": run.choice.agent }))
                .build();
            self.log_activity(entry);
        }
    }

    /// The person did something in `conv`: one entry, `kind` (`user.*`), the conversation as its
    /// target, a few small facts and how it ended.
    pub(super) fn log_user(
        &self,
        conv: &Conversation,
        kind: &str,
        outcome: ActivityOutcome,
        data: Value,
    ) {
        // The header's own flag: a conversation just ended is gone from the store, so the
        // store's lookup in `log_activity` no longer knows it.
        if conv.secret {
            return;
        }
        let Some(ws) = &conv.workspace else {
            return;
        };
        let entry = CoreRecord::new(
            ws.clone(),
            ActivityInterface::User,
            kind,
            conv.id.to_string(),
        )
        .ended(outcome, None)
        .in_conversation(&conv.id)
        .with_data(data)
        .build();
        self.log_activity(entry);
    }

    /// The person sent a message in conversation `id` (`queued`: it waits for the turn in
    /// progress). Called by the server for the person's own sends, not for an agent's
    /// (`papote.send_message`). The text is never recorded. Logs nothing for a conversation
    /// that cannot be read or is outside a workspace.
    pub async fn record_message(&self, id: &ConversationId, queued: bool) {
        if let Ok(conv) = self.conversation(id).await {
            let data = json!({ "queued": queued });
            self.log_user(&conv, kinds::USER_MESSAGE, ActivityOutcome::Allowed, data);
        }
    }

    /// The person stopped turn `run` of conversation `id`.
    pub async fn record_stop(&self, id: &ConversationId, run: &RunId) {
        if let Ok(conv) = self.conversation(id).await {
            let data = json!({ "turn": run.to_string() });
            self.log_user(&conv, kinds::USER_STOP, ActivityOutcome::Allowed, data);
        }
    }

    /// The person set `conv` to the state it now has: `done` or `ended` close it, `your-turn`
    /// reopens it. The other states are never the person's to set (a turn that runs, waits on a
    /// card or was cut off by a restart): nothing to log.
    pub fn record_state(&self, conv: &Conversation) {
        let kind = match conv.state {
            ConversationState::Done | ConversationState::Ended => kinds::USER_CLOSE,
            ConversationState::YourTurn => kinds::USER_REOPEN,
            ConversationState::Working
            | ConversationState::NeedsYou
            | ConversationState::Interrupted => return,
        };
        let data = json!({ "state": conv.state });
        self.log_user(conv, kind, ActivityOutcome::Allowed, data);
    }

    /// The person changed these settings of workspace `ws` (the names of the fields `patch`
    /// sets, never their values).
    pub fn record_settings(&self, ws: &WorkspaceSlug, patch: &SettingsPatch) {
        let keys: Vec<String> = match serde_json::to_value(patch) {
            Ok(Value::Object(fields)) => fields
                .into_iter()
                .filter(|(_, v)| !v.is_null())
                .map(|(k, _)| k)
                .collect(),
            _ => return,
        };
        if keys.is_empty() {
            return;
        }
        let entry = CoreRecord::new(
            ws.clone(),
            ActivityInterface::User,
            kinds::USER_SETTING,
            ws.as_str(),
        )
        .with_data(json!({ "keys": keys }))
        .build();
        self.log_activity(entry);
    }
}

/// The plugin a dotted tool belongs to, else the core.
fn owner_of(tool: &str) -> GrantOwner {
    plugin_tool(tool).map_or_else(GrantOwner::core, |(plugin, _)| GrantOwner::from(plugin))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_refusal_is_told_from_a_failure_by_its_words() {
        assert_eq!(
            tool_outcome(false, "done"),
            (ActivityOutcome::Allowed, None)
        );
        let level = "refused by the agent's approval level: git.push is not allowed here\nmore";
        assert_eq!(
            tool_outcome(true, level),
            (
                ActivityOutcome::Refused,
                Some("refused by the agent's approval level: git.push is not allowed here".into())
            )
        );
        let declined = tool_outcome(true, "The person declined to run git.push. Reason: no.");
        assert_eq!(declined.0, ActivityOutcome::Refused);
        let failed = tool_outcome(true, &"x".repeat(REASON_CHARS + 50));
        assert_eq!(failed.0, ActivityOutcome::Failed);
        assert_eq!(failed.1.map(|r| r.chars().count()), Some(REASON_CHARS));
    }

    #[test]
    fn an_agent_call_is_read_by_its_mode_and_never_by_an_odd_one() {
        let call = json!({ "agent": "reviewer", "mode": "nested", "task": "secret task" });
        assert_eq!(
            agent_call_of(&call),
            Some(("nested", "reviewer".to_owned()))
        );
        assert_eq!(agent_call_of(&json!({ "agent": "a", "mode": "fly" })), None);
        assert_eq!(agent_call_of(&json!({ "mode": "new" })), None);
    }

    #[test]
    fn a_tool_belongs_to_its_plugin_and_a_core_tool_to_papote() {
        assert_eq!(owner_of("git.push").as_str(), "git");
        assert!(owner_of("papote.ask").is_core());
    }
}
