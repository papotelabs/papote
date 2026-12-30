//! The core's own records in Activity of what agents and the person did: a tool an agent called
//! (`tool.call`), something an agent asked of the person or of another agent (`request.*`), and
//! something the person did (`user.*`). They are for the person to follow, and for what reacts
//! to them later (triggers), so each has a stable dotted `kind` that matches by prefix, a
//! `target`, an outcome, the conversation when there is one, and a few small facts in `data`.
//!
//! Never the arguments of a call, its result, the text of a message or an answer, or a secret.
//! They are written under `papote`, or under the plugin whose tool was called, through the same
//! sink as the other entries; a plugin writes none of these interfaces (a runner's report of one
//! is refused, [`Activity::from_runner`]).

use super::activity::{Activity, ActivityInterface, ActivityOutcome, cut};
use super::activity_event::MAX_EVENT_DATA;
use super::names::GrantOwner;
use crate::ids::WorkspaceSlug;
use serde_json::Value;

/// An agent called a tool.
pub const TOOL_CALL: &str = "tool.call";

/// A card an agent raised: `papote.ask`.
pub const REQUEST_ASK: &str = "request.ask";
/// A card an agent raised: `papote.confirm`.
pub const REQUEST_CONFIRM: &str = "request.confirm";
/// A card an agent raised: `papote.request_permission`.
pub const REQUEST_PERMISSION: &str = "request.permission";
/// A card an agent raised: `papote.request_tool`.
pub const REQUEST_TOOL: &str = "request.tool";
/// A card an agent raised: `papote.propose_plugin`.
pub const REQUEST_PLUGIN: &str = "request.plugin";
/// A card an agent raised: `papote.link_mcp`.
pub const REQUEST_LINK: &str = "request.link";
/// A card an agent raised: `papote.propose_lesson`.
pub const REQUEST_LESSON: &str = "request.lesson";
/// A tool call held on the approval level's card, the person's go-ahead.
pub const REQUEST_GATE: &str = "request.gate";
/// Any other card an agent's call raised (a plugin's tool); `data.card` names its kind.
pub const REQUEST_CARD: &str = "request.card";
/// The prefix of an agent's call of another: `request.agent.nested`, `.handoff`, `.new`,
/// `.start`, by the call's mode.
pub const REQUEST_AGENT: &str = "request.agent";

/// The person answered a card (`data.decision`: `answered` or `declined`; `data.card` its kind).
pub const USER_ANSWER: &str = "user.answer";
/// The person sent a message (`data.queued` when it waited for a turn in progress).
pub const USER_MESSAGE: &str = "user.message";
/// The person stopped a turn.
pub const USER_STOP: &str = "user.stop";
/// The person marked a conversation done or ended it (`data.state`).
pub const USER_CLOSE: &str = "user.conversation.close";
/// The person reopened a conversation.
pub const USER_REOPEN: &str = "user.conversation.reopen";
/// A workspace setting changed (`data.keys` names them, never the values).
pub const USER_SETTING: &str = "user.setting";

/// One entry of the core's own record, built step by step. The owner is `papote` until
/// [`CoreRecord::by`] says otherwise; the outcome is `allowed` until [`CoreRecord::ended`].
#[derive(Debug, Clone)]
pub struct CoreRecord(Activity);

impl CoreRecord {
    /// A record of `interface` (one of [`ActivityInterface::is_core_record`]) with `kind`, about
    /// `target`, in `workspace`.
    pub fn new(
        workspace: WorkspaceSlug,
        interface: ActivityInterface,
        kind: impl Into<String>,
        target: impl Into<String>,
    ) -> Self {
        let mut a = Activity::one(
            workspace,
            GrantOwner::core(),
            interface,
            target.into(),
            ActivityOutcome::Allowed,
            0,
            None,
        );
        a.kind = Some(kind.into());
        Self(a)
    }

    /// Written under this owner, the plugin whose tool it is.
    pub fn by(mut self, owner: impl Into<GrantOwner>) -> Self {
        self.0.plugin = owner.into();
        self
    }

    /// How it ended, and why when it did not go through (cut like any reason).
    pub fn ended(mut self, outcome: ActivityOutcome, reason: Option<String>) -> Self {
        self.0.outcome = outcome;
        self.0.reason = reason.map(cut);
        self
    }

    /// For this conversation.
    pub fn in_conversation(mut self, id: impl ToString) -> Self {
        self.0.conversation = Some(id.to_string());
        self
    }

    /// With small structured facts. Kept only when they fit [`MAX_EVENT_DATA`] bytes: an
    /// oversized one is left out, never cut.
    pub fn with_data(mut self, data: Value) -> Self {
        let fits = serde_json::to_string(&data).is_ok_and(|text| text.len() <= MAX_EVENT_DATA);
        self.0.data = fits.then_some(data);
        self
    }

    /// The entry.
    pub fn build(self) -> Activity {
        self.0
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)] // a broken test setup panics
mod tests {
    use super::*;
    use crate::plugin::activity::MAX_ACTIVITY_TEXT;
    use crate::plugin::names::PluginId;
    use serde_json::json;

    fn ws() -> WorkspaceSlug {
        WorkspaceSlug::parse("main").expect("a valid slug")
    }

    #[test]
    fn a_record_carries_its_kind_conversation_and_data_and_no_sandbox_fields() {
        let plugin = PluginId::parse("git").expect("a valid id");
        let a = CoreRecord::new(ws(), ActivityInterface::Tool, TOOL_CALL, "git.push")
            .by(&plugin)
            .ended(ActivityOutcome::Refused, Some("not allowed".into()))
            .in_conversation("c_1")
            .with_data(json!({ "n": 1 }))
            .build();
        assert_eq!(a.plugin, plugin);
        assert_eq!(a.kind.as_deref(), Some("tool.call"));
        assert_eq!(a.outcome, ActivityOutcome::Refused);
        assert_eq!(a.reason.as_deref(), Some("not allowed"));
        assert_eq!(a.conversation.as_deref(), Some("c_1"));
        assert_eq!(a.data, Some(json!({ "n": 1 })));
        assert_eq!((a.count, a.bytes, a.access), (1, 0, None));
        let v = serde_json::to_value(&a).expect("serializes");
        assert_eq!(v["interface"], "tool");
        assert_eq!(v["kind"], "tool.call");
        let back: Activity = serde_json::from_value(v).expect("reads back");
        assert_eq!(back, a);
    }

    #[test]
    fn a_long_reason_is_cut_and_oversized_data_left_out() {
        let long = "é".repeat(MAX_ACTIVITY_TEXT + 3);
        let a = CoreRecord::new(ws(), ActivityInterface::User, USER_STOP, "c_1")
            .ended(ActivityOutcome::Failed, Some(long))
            .with_data(json!({ "big": "x".repeat(MAX_EVENT_DATA + 1) }))
            .build();
        assert_eq!(a.reason.map(|r| r.chars().count()), Some(MAX_ACTIVITY_TEXT));
        assert_eq!(a.data, None);
        assert_eq!(a.plugin, GrantOwner::core());
    }
}
