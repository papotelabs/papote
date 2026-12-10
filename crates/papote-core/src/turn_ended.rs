//! `turn.ended`: a turn of a conversation of a workspace ended, for the views of that workspace
//! (the shell hands it to a view's `onTurnEnd`). An event, not a patch: the conversation's
//! header (`state`) and its `turns` already carry the end for whoever watches them; this says
//! it once, with how it ended, to whoever watches the workspace.
//!
//! Sent when a turn of the person's message (never a nested run) completes or is stopped:
//! once per turn, after the end is saved. A turn that waits on a card has not ended.

use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The server notification, sent to the connections watching `workspace/<slug>`.
pub const TURN_ENDED: &str = "turn.ended";

/// How a turn ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TurnOutcome {
    /// It ended normally; the conversation is the person's turn.
    Completed,
    /// It ended normally and the agent closed the conversation (`papote.close`): `ended`.
    Closed,
    /// The person stopped it (**Stop**, or Stop on one of its cards).
    Stopped,
}

/// `turn.ended` params.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, rename = "TurnEndedParams")]
pub struct TurnEnded {
    /// The conversation's workspace: only conversations of a workspace are told.
    pub workspace: WorkspaceSlug,
    /// The conversation.
    pub conversation: ConversationId,
    /// The turn that ended.
    pub turn: RunId,
    /// How.
    pub outcome: TurnOutcome,
}
