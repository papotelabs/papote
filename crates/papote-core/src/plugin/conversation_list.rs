//! `conversation.list` (wiki: Plugin runtime › Protocol, `conversation.*`): the conversations
//! of the plugin's workspace as a dashboard shows them (who needs the person, what works now,
//! what it spent, which tags), for a plugin granted `permissions.host: ["conversations.read"]`
//! ([`crate::plugin::host::HostCapability::ConversationsRead`]), which the host checks at each
//! request. Only the plugin's own workspace: the host names it, never the params.
//!
//! - **Never content.** A row holds a header's facts (id, title, state, tags, agent, dates,
//!   costs) and its turn in progress's counters. Never a message, a prompt, a tool's input or
//!   output, a card's data or a file: a conversation that needs the person says only which
//!   family of card it waits on ([`WaitingOn`]).
//! - **Costs**, in millionths of a US dollar: `costMicros` is the conversation's total as its
//!   header keeps it (auto titles included); `turn.costMicros` is the turn in progress's spend
//!   so far, its nested runs included. With `since`, `spend` lists the conversation's turns
//!   started at or after it, each one's start and cost, for a panel to sum by day or week: the
//!   store keeps a cost per turn, not per day, so a turn counts whole on the day it started.
//! - **Live.** After the workspace's list changes, the host tells the plugin's views
//!   [`CHANGED_EVENT`] (a `view.event`, data `null`), at most about once a second per
//!   workspace; a view then lists again.
//!
//! The engine reads the store ([`crate::engine::Engine::plugin_list_conversations`]); what is
//! here is pure, so it is tested without one.

use crate::card::CardBody;
use crate::conversation::{Conversation, ConversationState, Turn, TurnStatus, WorkspaceSettings};
use crate::housekeeping::normalize_tag;
use crate::ids::ConversationId;
use crate::plugin::conversation_tags::TagRefusal;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// The request: `{ states?, tag?, since?, limit? }` → [`ConversationList`].
pub const LIST: &str = "conversation.list";
/// The `view.event` the host sends the plugin's views once the list changed.
pub const CHANGED_EVENT: &str = "conversations.changed";
/// Most rows one answer holds when the params set no `limit`.
pub const LIST_DEFAULT: u32 = 50;
/// Most rows one answer holds.
pub const LIST_MAX: u32 = 200;

/// The params of [`LIST`], every one optional.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ConversationListParams {
    /// Only the conversations in one of these states (as the list shows them: `needs-you`
    /// while a card waits for the person; `needs-you` also keeps the `interrupted` ones).
    /// Absent or empty: every state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub states: Option<Vec<ConversationState>>,
    /// Only the conversations carrying this tag, written as it is kept (lower case, spaces as
    /// `-`; a plugin's own as `<plugin id>:<tag>`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub tag: Option<String>,
    /// Only the conversations active at or after this time (milliseconds since the Unix
    /// epoch); each row then carries `spend`, its turns started since.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub since: Option<Timestamp>,
    /// Most rows answered, 1 to [`LIST_MAX`]; [`LIST_DEFAULT`] when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub limit: Option<u32>,
}

/// [`ConversationListParams`], checked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConversationQuery {
    /// The states kept; empty keeps every one.
    pub states: Vec<ConversationState>,
    /// The tag kept, normalised as tags are kept.
    pub tag: Option<String>,
    /// The earliest last activity kept.
    pub since: Option<Timestamp>,
    /// Most rows: 1 to [`LIST_MAX`].
    pub limit: usize,
}

impl ConversationQuery {
    /// Reads the params (`null` is `{}`); an unknown key, a bad state or a `limit` out of 1 to
    /// [`LIST_MAX`] is [`TagRefusal::Invalid`]. An empty tag filters nothing.
    pub fn parse(params: &Value) -> Result<Self, TagRefusal> {
        let invalid = |e: String| TagRefusal::Invalid(format!("{LIST}: invalid params: {e}"));
        let p: ConversationListParams = match params {
            Value::Null => ConversationListParams::default(),
            Value::Object(_) => {
                serde_json::from_value(params.clone()).map_err(|e| invalid(e.to_string()))?
            }
            _ => return Err(invalid("params must be an object".into())),
        };
        let limit = p.limit.unwrap_or(LIST_DEFAULT);
        if !(1..=LIST_MAX).contains(&limit) {
            return Err(invalid(format!("limit must be 1 to {LIST_MAX}")));
        }
        Ok(Self {
            states: p.states.unwrap_or_default(),
            tag: p.tag.map(|t| normalize_tag(&t)).filter(|t| !t.is_empty()),
            since: p.since,
            limit: usize::try_from(limit).unwrap_or(usize::MAX),
        })
    }

    /// Whether `conv`, shown in `state`, is one the query keeps.
    pub fn keeps(&self, conv: &Conversation, state: ConversationState) -> bool {
        // An interrupted conversation needs the person too: `needs-you` keeps it.
        let wanted = |s: ConversationState| self.states.contains(&s);
        // A secret conversation is in no plugin's list: a plugin keeps what it is shown.
        !conv.secret
            && (self.states.is_empty()
                || wanted(state)
                || (state == ConversationState::Interrupted && wanted(ConversationState::NeedsYou)))
            && self.tag.as_ref().is_none_or(|t| conv.tags.contains(t))
            && self.since.is_none_or(|since| conv.updated_at >= since)
    }
}

/// The answer of [`LIST`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ConversationList {
    /// The rows, last active first, at most the query's `limit`.
    pub conversations: Vec<ListedConversation>,
    /// How many conversations matched, `limit` aside.
    pub total: u32,
    /// The workspace's per-turn caps, for reference.
    pub caps: TurnCaps,
}

/// One conversation of [`ConversationList`]: its header's facts, never its content.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct ListedConversation {
    /// Its id: a view links it as `/w/<workspace>?c=<id>`.
    pub id: ConversationId,
    /// Its title, `""` until its first message.
    pub title: String,
    /// Its state as the list shows it.
    pub state: ConversationState,
    /// Its tags, in the order added.
    pub tags: Vec<String>,
    /// The agent that runs it.
    pub agent: String,
    /// When it was created.
    pub created_at: Timestamp,
    /// When it last changed.
    pub last_active_at: Timestamp,
    /// Its total spend, in millionths of a US dollar. On a subscription plan it is an estimate
    /// at list price that the plan covers: of it, `planCostMicros` is that estimate for the turns
    /// on a plan, so the dollars it spent are `costMicros - planCostMicros`.
    #[ts(type = "number")]
    pub cost_micros: u64,
    /// What its turns on a subscription plan used of the plan's five-hour window, in millionths
    /// of a percent point (5 % is `5_000_000`); 0 when none ran on a plan. Shown as a percent,
    /// never added to dollars.
    #[serde(default)]
    #[ts(type = "number")]
    pub plan_micros: u64,
    /// The part of `costMicros` that is the estimated dollars of its turns on a plan.
    #[serde(default)]
    #[ts(type = "number")]
    pub plan_cost_micros: u64,
    /// Its turn in progress, running or waiting on a card; absent when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub turn: Option<TurnNow>,
    /// What it waits on, when it needs the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub waiting_on: Option<WaitingOn>,
    /// Its turns started at or after the query's `since`, oldest first; absent without `since`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub spend: Option<Vec<TurnSpend>>,
}

/// A conversation's turn in progress.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TurnNow {
    /// `running`, or `waiting` on a card.
    pub status: TurnStatus,
    /// When it started.
    pub started_at: Timestamp,
    /// Model calls made so far.
    pub steps: u32,
    /// Model calls allowed before it pauses; 0: no cap.
    pub step_allowance: u32,
    /// Spent so far, its nested runs included, in millionths of a US dollar.
    #[ts(type = "number")]
    pub cost_micros: u64,
    /// Spend allowed before it pauses; 0: no cap. In millionths of a US dollar, or, when
    /// `planMicros` is present, in millionths of a percent point of the plan's five-hour window
    /// (the cap `maxCostPerTurn` is in the unit of the turn's provider).
    #[ts(type = "number")]
    pub cost_allowance_micros: u64,
    /// What it has used of a subscription plan's five-hour window, its nested runs included, in
    /// millionths of a percent point (5 % is `5_000_000`). Present only for a turn on a plan:
    /// then the turn's cost is this, and `costMicros` is a dollar estimate the plan covers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub plan_micros: Option<u64>,
}

/// The family of the card a conversation that needs the person waits on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum WaitingOn {
    /// A go-ahead: `papote.confirm`, the approval level's gate, a plugin to add, an MCP link,
    /// lessons to apply.
    Approval,
    /// The agent's questions (`papote.ask`).
    Question,
    /// The turn reached its step or cost cap.
    Cap,
    /// Anything else: a failed turn, a working folder that could not be made, a plugin's own
    /// card.
    Other,
}

impl WaitingOn {
    /// The family of a card of kind `body`.
    pub fn of(body: &CardBody) -> Self {
        match body {
            CardBody::Question(_) => Self::Question,
            CardBody::Confirmation(_)
            | CardBody::AddPlugin(_)
            | CardBody::LinkMcp(_)
            | CardBody::Lessons(_) => Self::Approval,
            CardBody::BudgetPaused(_) => Self::Cap,
            _ => Self::Other,
        }
    }
}

/// One turn's spend, for [`ListedConversation::spend`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TurnSpend {
    /// When it started.
    pub started_at: Timestamp,
    /// What it spent, its nested runs included, in millionths of a US dollar.
    #[ts(type = "number")]
    pub cost_micros: u64,
    /// What it used of a subscription plan's five-hour window, in millionths of a percent point
    /// (5 % is `5_000_000`); present only for a turn on a plan, whose `costMicros` is then a
    /// dollar estimate the plan covers, not to be added to the dollars of other turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub plan_micros: Option<u64>,
}

/// The workspace's caps on one turn; 0 is no cap.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TurnCaps {
    /// Model calls one turn may make before it pauses.
    pub max_steps_per_turn: u32,
    /// What one turn may spend before it pauses, in the unit of the turn's provider: US dollars
    /// on a pay-per-token provider, percent of the plan's five-hour window (5 is 5 %) on a
    /// provider billed by a subscription plan. A turn's unit is told by its `planMicros`.
    pub max_cost_per_turn: f64,
}

impl TurnCaps {
    /// The caps of a workspace's settings.
    pub fn of(settings: &WorkspaceSettings) -> Self {
        Self {
            max_steps_per_turn: settings.max_steps_per_turn,
            max_cost_per_turn: settings.max_cost_per_turn,
        }
    }
}

/// The conversations of `all` (each with the state the list shows) that `q` keeps, last active
/// first (then by id, newest first), at most `q.limit`, and how many matched.
pub fn select(
    mut all: Vec<(Conversation, ConversationState)>,
    q: &ConversationQuery,
) -> (Vec<(Conversation, ConversationState)>, usize) {
    all.retain(|(c, state)| q.keeps(c, *state));
    all.sort_by(|(a, _), (b, _)| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.id.as_str().cmp(a.id.as_str()))
    });
    let total = all.len();
    all.truncate(q.limit);
    (all, total)
}

/// Whether a turn in `status` is in progress.
fn open(status: TurnStatus) -> bool {
    matches!(status, TurnStatus::Running | TurnStatus::Waiting)
}

/// The turn in progress among a conversation's `turns`: its latest top-level turn running or
/// waiting, its spend with that of the nested runs still in progress (a nested run's cost is
/// added to its caller's turn only when it ends).
pub fn turn_now(turns: &[Turn]) -> Option<TurnNow> {
    let top = turns
        .iter()
        .filter(|t| !t.is_nested() && open(t.status))
        .max_by_key(|t| t.started_at)?;
    let nested: u64 = turns
        .iter()
        .filter(|t| t.is_nested() && open(t.status) && t.started_at >= top.started_at)
        .fold(0, |sum, t| sum.saturating_add(t.cost_micros));
    // A caller not on a plan does not count a nested run's plan use: its cap has one unit.
    let nested_plan: u64 = turns
        .iter()
        .filter(|t| t.is_nested() && open(t.status) && t.started_at >= top.started_at)
        .fold(0, |sum, t| sum.saturating_add(t.plan_micros.unwrap_or(0)));
    Some(TurnNow {
        status: top.status,
        started_at: top.started_at,
        steps: top.steps,
        step_allowance: top.step_allowance,
        cost_micros: top.cost_micros.saturating_add(nested),
        cost_allowance_micros: top.cost_allowance_micros,
        plan_micros: top.plan_micros.map(|p| p.saturating_add(nested_plan)),
    })
}

/// The top-level turns of `turns` started at or after `since`, oldest first: their cost holds
/// their nested runs', so these are not counted twice.
pub fn spend_since(turns: &[Turn], since: Timestamp) -> Vec<TurnSpend> {
    let mut out: Vec<TurnSpend> = turns
        .iter()
        .filter(|t| !t.is_nested() && t.started_at >= since)
        .map(|t| TurnSpend {
            started_at: t.started_at,
            cost_micros: t.cost_micros,
            plan_micros: t.plan_micros,
        })
        .collect();
    out.sort_by_key(|s| s.started_at);
    out
}

/// A row of the answer: `conv`'s facts in `state`, with what the engine read beside it.
pub fn row(
    conv: Conversation,
    state: ConversationState,
    turn: Option<TurnNow>,
    waiting_on: Option<WaitingOn>,
    spend: Option<Vec<TurnSpend>>,
) -> ListedConversation {
    let (plan_micros, plan_cost_micros) = conv
        .outside_session
        .as_deref()
        .map_or((0, 0), |s| (s.plan_micros, s.plan_cost_micros));
    ListedConversation {
        id: conv.id,
        title: conv.title,
        state,
        tags: conv.tags,
        agent: conv.agent,
        created_at: conv.created_at,
        last_active_at: conv.updated_at,
        cost_micros: conv.cost_micros,
        plan_micros,
        plan_cost_micros,
        turn,
        waiting_on,
        spend,
    }
}

#[cfg(test)]
#[path = "conversation_list_tests.rs"]
mod tests;
