//! A turn and its place in the calls of agents: a child of [`super`], which re-exports it.

use crate::ids::{ConversationId, RunId, ToolCallId};
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Where a turn is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TurnStatus {
    /// The loop runs it (or ran it when Papote stopped: then it is interrupted on start).
    Running,
    /// Suspended on a pending card; survives a restart.
    Waiting,
    /// Ended normally.
    Completed,
    /// The person stopped it: **Stop** on a card, or `conversation.stop`.
    Stopped,
}

/// One turn: the loop's run for one person's message, until it ends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Turn {
    /// Its id.
    pub id: RunId,
    /// Its conversation.
    pub conversation_id: ConversationId,
    /// Where it is.
    pub status: TurnStatus,
    /// Model calls made so far.
    pub steps: u32,
    /// Model calls allowed before the next pause: the setting, raised by each **Continue once**.
    /// 0: no cap, as the setting's 0.
    pub step_allowance: u32,
    /// Spent so far, in millionths of a US dollar.
    #[ts(type = "number")]
    pub cost_micros: u64,
    /// Spend allowed before the next pause, in millionths of a US dollar. 0: no cap, as the
    /// setting's 0.
    #[ts(type = "number")]
    pub cost_allowance_micros: u64,
    /// What the turn has used of a subscription plan's five-hour window, in millionths of a
    /// percent point (5 % is `5_000_000`): how much the window's utilization rose during the
    /// turn ([`crate::outside::PlanWindow::rise_micros`]). Present once the turn is known to
    /// run on a plan (the conversation's session had a five-hour reading when it started, or
    /// the provider reported one meanwhile); absent on a pay-per-token turn. When present it
    /// is the turn's cost, in `costMicros`'s place: `costAllowanceMicros` and the cost cap
    /// (`maxCostPerTurn`) are then percent points in millionths, not dollars, and
    /// `costMicros` stays an estimate in dollars the plan covers. A nested run's use is added
    /// to its caller's when it ends.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub plan_micros: Option<u64>,
    /// The last five-hour reading `planMicros` counted up to; the next one counts from it.
    /// Absent until the provider reports the window during the turn: the first report counts
    /// from the reading the session held when the turn started.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plan_mark: Option<crate::outside::PlanWindow>,
    /// Set when Papote restarted mid-step: on resume, tool calls without a result are reported
    /// to the model as cut off instead of being run again.
    pub interrupted: bool,
    /// When it started: the person's message was saved.
    pub started_at: Timestamp,
    /// When it ended: `completed` or `stopped` (also a `turn-failed` card answered with Stop).
    /// Absent while it runs or waits on a card. `endedAt - startedAt` is the turn's duration,
    /// waits on cards included.
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_at: Option<Timestamp>,
    /// Set on a **nested run** (`papote.call_agent` with `mode: "nested"`): the call that
    /// started it. Its messages are in the conversation under this turn's id and are left out
    /// of the caller's history; it is driven inside its caller's call, never on its own.
    /// Absent: a turn of the person's message.
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<TurnParent>,
    /// The agents this turn was handed over from (`papote.call_agent` with `mode: "handoff"`),
    /// first first. The agent running the turn is offered only the tools each of them has too,
    /// until the turn ends, so a handoff never widens the caller's tools. Saved with the turn,
    /// so the bound holds across a wait on a card and a restart. Absent: never handed over.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<String>>", optional)]
    pub handed_from: Vec<String>,
    /// Set on the turn of an automation's run: nobody is there to answer. It never waits on a
    /// card: what the approval level would ask about is refused, and a cap or a failure ends
    /// it (wiki: Automated notes › Unattended runs). Absent: a turn of the person's message.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub unattended: bool,
    /// The budget pool this turn draws on: the turn (a person's, never a nested run) that
    /// started its conversation with `papote.call_agent` mode `start`, or whose pool that turn
    /// drew on. That turn, its nested runs and every turn of the conversations it started,
    /// transitively, share its cost and step allowance. On such a turn `stepAllowance` and
    /// `costAllowanceMicros` are the pool's ceilings (what the pool's total spend may reach),
    /// not its own share; **Continue once** raises its ceiling. Absent: an ordinary turn, which
    /// the normal per-turn cap bounds (a turn the person starts in a started conversation is
    /// one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub pool: Option<RunId>,
}

/// The call a nested run answers, and the agent that runs it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TurnParent {
    /// The calling turn.
    pub turn: RunId,
    /// Its `papote.call_agent` call.
    pub tool_call: ToolCallId,
    /// The called agent's name (`mockups.designer`).
    pub agent: String,
    /// The called agent's own session at an outside agent (Claude Code), when it runs on
    /// one: never the conversation's, which is its caller's.
    #[ts(optional)]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outside_session: Option<Box<crate::outside::OutsideSession>>,
}

impl Turn {
    /// Whether it is a nested run.
    pub fn is_nested(&self) -> bool {
        self.parent.is_some()
    }

    /// What the turn has spent in the unit its cost cap is in: the plan's five-hour window in
    /// millionths of a percent point on a plan ([`Turn::plan_micros`]), else millionths of a
    /// US dollar.
    pub fn cap_spent_micros(&self) -> u64 {
        self.plan_micros.unwrap_or(self.cost_micros)
    }
}
