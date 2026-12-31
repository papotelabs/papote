//! Card records: what the core saves for each card it shows, and the person's answers.
//!
//! The core's kinds: `question` (from `papote.ask`), `confirmation` (from `papote.confirm` and
//! the gate), `notification` (from `papote.notify`), `secret` (from `papote.show_secret`),
//! `file` (from `papote.show_file`), `add-plugin` (from `papote.propose_plugin`), `link-mcp` (from `papote.link_mcp`), `agent-call` (from `papote.call_agent`),
//! `lessons` (from learning), and `budget-paused`, `turn-failed`, `working-folder-failed` and
//! `permission-refused` (raised by the core). `data` is written once when the card is shown; `status` and `outcome` change when the person answers (the answers and
//! outcomes are in [`crate::card_answer`], re-exported here).

use crate::call_agent::AgentCallData;
pub use crate::card_answer::*;
use crate::confirm::ConfirmationData;
use crate::ids::{CardId, ConversationId, RunId, ToolCallId};
use crate::learn::lesson::LessonsData;
use crate::link_mcp::LinkMcpData;
use crate::notify::NotificationData;
use crate::plugin::refused::PermissionRefusedData;
use crate::propose::AddPluginData;
use crate::show_file::FileCardData;
use crate::show_secret::SecretCardData;
use crate::time::Timestamp;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// `owner` of the core's own cards.
pub const CORE_OWNER: &str = "papote";

/// The record saved for a card.
///
/// `owner` decides how `kind` is read: the core's kinds for `papote`, the owner plugin's own
/// kinds otherwise (a plugin may reuse a core kind's name; it is still its own card). Reading
/// a record back follows the same rule (see the `Deserialize` impl in `card_serde`).
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Card {
    /// Its id.
    pub id: CardId,
    /// The conversation it was shown in.
    pub conversation_id: ConversationId,
    /// `papote` for the core's cards, else the plugin whose result carried it.
    pub owner: String,
    /// The tool call that made it; `null` when the core raised it.
    pub tool_call_id: Option<ToolCallId>,
    /// The turn it belongs to.
    pub turn_id: RunId,
    /// When it was shown.
    pub created_at: Timestamp,
    /// When it left `pending`; `null` while pending.
    pub settled_at: Option<Timestamp>,
    /// `kind` and `data`: what was shown, fixed once written.
    #[serde(flatten)]
    pub body: CardBody,
    /// Plain text where the card cannot be drawn.
    pub fallback: String,
    /// `pending` until the person answers; `null` for a card that waits for nobody. One
    /// exception: the `notification` card of `papote.call_agent` in mode `new` turns
    /// `declined` when the person rejects the conversation it prepared
    /// (`conversation.reject`), and `null` again when that conversation is restored.
    pub status: Option<CardStatus>,
    /// What the person chose; `null` until then.
    pub outcome: Option<CardOutcome>,
}

/// A card's state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum CardStatus {
    /// Waiting for the person.
    Pending,
    /// The person chose.
    Answered,
    /// The person said no or dismissed everything; on the `notification` card of
    /// `papote.call_agent` in mode `new`, the person rejected the conversation it prepared.
    Declined,
    /// The turn was stopped or abandoned.
    Expired,
}

/// A card's kind and the data shown, serialized as `"kind"` and `"data"` fields.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(tag = "kind", content = "data", rename_all = "kebab-case")]
#[ts(export)]
pub enum CardBody {
    /// From `papote.ask`.
    Question(QuestionData),
    /// From `papote.confirm`: the turn waits for **Confirm** or **Decline**.
    Confirmation(ConfirmationData),
    /// From `papote.notify`: waits for nobody (`status: null`).
    Notification(NotificationData),
    /// From `papote.show_secret`: the reference, never the value; waits for nobody.
    Secret(SecretCardData),
    /// From `papote.show_file`: files of the working folder kept as attachments of the
    /// conversation; waits for nobody (`status: null`).
    File(FileCardData),
    /// From `papote.propose_plugin`.
    AddPlugin(Box<AddPluginData>),
    /// From `papote.link_mcp`: the turn waits for **Link** or **Decline**.
    LinkMcp(Box<LinkMcpData>),
    /// From a `nested` `papote.call_agent`: the call and its run; waits for nobody.
    AgentCall(AgentCallData),
    /// The turn hit its cap (or a budget).
    BudgetPaused(BudgetPausedData),
    /// The turn's model call failed, or Papote restarted mid-step.
    TurnFailed(TurnFailedData),
    /// The plugin filling `conversation.workingFolder` could not make the conversation's folder
    /// (or says it is gone): the turn does not start until the person chooses.
    WorkingFolderFailed(WorkingFolderFailedData),
    /// A plugin was refused something a grant would cure. The turn does not wait for it.
    PermissionRefused(PermissionRefusedData),
    /// From `papote.propose_lesson` (the teacher): edits to what agents are told, each
    /// written only on **Apply**. Never skipped by an approval mode.
    Lessons(LessonsData),
    /// A plugin's card, from `_meta["papote/card"]` of its tool's result. Drawn by the owner's
    /// `conversation.card` view for that `kind`, or as `fallback` when there is none.
    #[serde(untagged)]
    Plugin(PluginCard),
}

/// A plugin card's `kind` and `data`, as the tool result gave them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct PluginCard {
    /// Resolved within the owner plugin: two plugins may share a kind.
    pub kind: String,
    /// The plugin's own shape; fixed once shown.
    #[ts(type = "unknown")]
    pub data: serde_json::Value,
}

/// `question` data: the questions as the model sent them ("Other" is not saved).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct QuestionData {
    /// One entry per decision, 1 to 4.
    pub questions: Vec<Question>,
}

/// One question of a `question` card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct Question {
    /// Complete, ending with a question mark.
    pub question: String,
    /// Chip label, 1 to 12 characters.
    pub header: String,
    /// 2 to 4 options, the recommended one first.
    pub options: Vec<QuestionOption>,
    /// Several choices allowed.
    #[serde(default)]
    pub multi_select: bool,
}

/// One option of a question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct QuestionOption {
    /// A few words, unique within the question.
    pub label: String,
    /// What choosing it means.
    pub description: String,
    /// Markdown shown beside the focused option.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub preview: Option<String>,
}

/// Which budget a `budget-paused` card is about. Slice 1 raises only `turn`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum BudgetScope {
    /// The workspace's monthly budget.
    Workspace,
    /// A provider's monthly budget.
    Provider,
    /// The per-turn cap.
    Turn,
}

/// Which per-turn setting was reached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TurnCap {
    /// Max steps per turn.
    Steps,
    /// Max cost per turn.
    Cost,
}

/// What a cost cap's `spent` and `limit` are counted in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum CapUnit {
    /// US dollars (`currency` says `USD`): a pay-per-token provider.
    Usd,
    /// Percent of the subscription plan's five-hour window: a provider billed by a plan.
    PlanPercent,
}

/// `budget-paused` data. For `scope: "turn"`: `cap`, `spent` (steps, USD or percent of the plan's
/// five-hour window so far), `limit` (the setting's value), `unit` and `currency` only for `cost`
/// (`currency` only in dollars), no `period`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct BudgetPausedData {
    /// Which budget.
    pub scope: BudgetScope,
    /// For `turn`: the setting reached.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub cap: Option<TurnCap>,
    /// Workspace or provider name, for the monthly scopes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub name: Option<String>,
    /// Count or amount so far.
    pub spent: f64,
    /// The limit's value.
    pub limit: f64,
    /// ISO 4217 code, for amounts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub currency: Option<String>,
    /// For a `cost` cap: what `spent` and `limit` are in, `usd` or `plan-percent`. Absent on
    /// a card saved before it existed (dollars) and on the other caps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub unit: Option<CapUnit>,
    /// For a `cost` cap in `plan-percent`: whether the provider reported the plan's window
    /// during the turn. `false`: the turn started from the last reading it knew and no newer
    /// one came, so `spent` is not measured (0) and the cap cannot have been reached by it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub measured: Option<bool>,
    /// `month` for the monthly scopes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub period: Option<String>,
}

/// Why a turn failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TurnFailedReason {
    /// The provider could not be reached or is overloaded.
    ProviderUnavailable,
    /// The provider asked to wait.
    RateLimit,
    /// The conversation no longer fits the model's context.
    ContextFull,
    /// The key is missing or refused.
    Authentication,
    /// Summarising failed (later slices).
    CompactionFailed,
    /// Papote restarted while the turn was running: **Resume** or **Stop**.
    Interrupted,
    /// No tier is mapped on the provider (later slices).
    NoTierMapped,
    /// Anything else.
    Other,
}

/// `turn-failed` data.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct TurnFailedData {
    /// Why.
    pub reason: TurnFailedReason,
    /// The provider of the failed call.
    pub provider: String,
    /// The model of the failed call.
    pub model: String,
    /// The provider's text, secrets removed.
    pub message: String,
    /// The wait the provider asked for, when it said.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub retry_after_seconds: Option<u32>,
}

/// `working-folder-failed` data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkingFolderFailedData {
    /// The plugin that fills `conversation.workingFolder`.
    pub plugin: String,
    /// Why: its error text, cut; "The folder no longer exists" when `resolve` said it is gone.
    pub message: String,
    /// `resolve` found the folder gone after a restart (absent: `create` failed, or `resolve`
    /// could not tell). **Retry** then makes a new folder.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub gone: bool,
}

impl Card {
    /// The card's kind, as in the record.
    pub fn kind(&self) -> &str {
        match &self.body {
            CardBody::Question(_) => "question",
            CardBody::Confirmation(_) => "confirmation",
            CardBody::Notification(_) => "notification",
            CardBody::Secret(_) => "secret",
            CardBody::File(_) => "file",
            CardBody::AddPlugin(_) => "add-plugin",
            CardBody::LinkMcp(_) => "link-mcp",
            CardBody::AgentCall(_) => "agent-call",
            CardBody::BudgetPaused(_) => "budget-paused",
            CardBody::TurnFailed(_) => "turn-failed",
            CardBody::WorkingFolderFailed(_) => "working-folder-failed",
            CardBody::PermissionRefused(_) => "permission-refused",
            CardBody::Lessons(_) => "lessons",
            CardBody::Plugin(card) => &card.kind,
        }
    }
}

/// Reads a record by its `owner`: the core's kinds for `papote`, a [`PluginCard`] otherwise.
mod card_serde {
    use super::{CORE_OWNER, Card, CardBody, CardStatus, PluginCard};
    use crate::ids::{CardId, ConversationId, RunId, ToolCallId};
    use crate::time::Timestamp;
    use serde::de::Error as _;
    use serde::{Deserialize, Deserializer};
    use serde_json::{Value, json};

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Raw {
        id: CardId,
        conversation_id: ConversationId,
        owner: String,
        tool_call_id: Option<ToolCallId>,
        turn_id: RunId,
        created_at: Timestamp,
        settled_at: Option<Timestamp>,
        kind: String,
        #[serde(default)]
        data: Value,
        fallback: String,
        status: Option<CardStatus>,
        outcome: Option<Value>,
    }

    impl<'de> Deserialize<'de> for Card {
        fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
            let raw = Raw::deserialize(d)?;
            let outcome = match raw.outcome {
                Some(v) if raw.owner == CORE_OWNER => Some(
                    crate::card_answer::outcome_of_kind(&raw.kind, v).map_err(D::Error::custom)?,
                ),
                Some(v) => Some(serde_json::from_value(v).map_err(D::Error::custom)?),
                None => None,
            };
            let body = if raw.owner == CORE_OWNER {
                let tagged = json!({ "kind": raw.kind, "data": raw.data });
                match serde_json::from_value::<CardBody>(tagged).map_err(D::Error::custom)? {
                    CardBody::Plugin(p) => {
                        return Err(D::Error::custom(format!(
                            "unknown core card kind {:?}",
                            p.kind
                        )));
                    }
                    body => body,
                }
            } else {
                CardBody::Plugin(PluginCard {
                    kind: raw.kind,
                    data: raw.data,
                })
            };
            Ok(Card {
                id: raw.id,
                conversation_id: raw.conversation_id,
                owner: raw.owner,
                tool_call_id: raw.tool_call_id,
                turn_id: raw.turn_id,
                created_at: raw.created_at,
                settled_at: raw.settled_at,
                body,
                fallback: raw.fallback,
                status: raw.status,
                outcome,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn record(owner: &str, kind: &str, data: serde_json::Value) -> serde_json::Value {
        json!({
            "id": "k_01JD3X9A2K0000000000000000", "conversationId": "c_01JD3X9A2K0000000000000000",
            "owner": owner, "toolCallId": "toolu_1", "turnId": "r_01JD3X9A2K0000000000000000",
            "createdAt": 1, "settledAt": null, "kind": kind, "data": data,
            "fallback": "f", "status": null, "outcome": null
        })
    }

    #[test]
    fn the_owner_decides_how_kind_is_read() {
        let questions = json!({ "questions": [] });
        let core: Card =
            serde_json::from_value(record("papote", "question", questions.clone())).unwrap();
        assert!(matches!(core.body, CardBody::Question(_)));
        // A plugin may name a core kind: it stays the plugin's card.
        let plugin: Card = serde_json::from_value(record("demo", "question", questions)).unwrap();
        assert!(matches!(&plugin.body, CardBody::Plugin(p) if p.kind == "question"));
        assert_eq!(plugin.kind(), "question");
        let back = serde_json::to_value(&plugin).unwrap();
        assert_eq!(back["kind"], "question");
        assert_eq!(back["owner"], "demo");
        assert!(serde_json::from_value::<Card>(record("papote", "dice", json!({}))).is_err());
    }

    #[test]
    fn an_agent_call_card_is_saved_and_read_back_with_its_outcome() {
        let data = json!({ "agent": "reviewer", "task": "Review it.", "run": "r_01JD3X9A2K0000000000000001" });
        let mut raw = record("papote", "agent-call", data);
        raw["outcome"] = json!({ "outcome": "stopped" });
        let card: Card = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(card.kind(), "agent-call");
        assert!(matches!(&card.body, CardBody::AgentCall(d) if d.agent == "reviewer"));
        assert_eq!(
            card.outcome,
            Some(CardOutcome::AgentCall(
                crate::call_agent::AgentCallOutcome {
                    outcome: crate::call_agent::AgentCallEnd::Stopped
                }
            ))
        );
        assert_eq!(serde_json::to_value(&card).unwrap(), raw);
    }
}
