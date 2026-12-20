//! What the person answers to a card (`card.answer`) and what is saved of it (the outcome).
//!
//! Re-exported by [`crate::card`], where the records live.

use crate::call_agent::AgentCallOutcome;
use crate::confirm::{ConfirmChoice, ConfirmationOutcome};
use crate::ids::AttachmentId;
use crate::learn::lesson::{LessonAnswer, LessonsOutcome};
use crate::link::LinkDraft;
use crate::link_mcp::{LinkMcpChoice, LinkMcpOutcome};
use crate::notify::NotificationOutcome;
use crate::plugin::added::AddPlan;
use crate::plugin::refused::{PermissionChoice, PermissionRefusedOutcome};
use crate::propose::{AddChoice, AddPluginOutcome};
use crate::show_secret::SecretOutcome;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// What the person chose, saved when the card leaves `pending`. Written by shape (untagged);
/// read back by the card's kind, so the variants' order does not decide.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(untagged)]
#[ts(export)]
pub enum CardOutcome {
    /// For `lessons`: first, as its `lessons` field tells it from every other outcome.
    Lessons(LessonsOutcome),
    /// For `agent-call`, once its nested run ended; its `outcome` field tells it apart.
    AgentCall(AgentCallOutcome),
    /// For `question`.
    Question(QuestionOutcome),
    /// For `budget-paused` and `turn-failed`.
    Choice(ChoiceOutcome),
    /// For `add-plugin`.
    AddPlugin(AddPluginOutcome),
    /// For `link-mcp`.
    LinkMcp(LinkMcpOutcome),
    /// For `permission-refused`.
    PermissionRefused(PermissionRefusedOutcome),
    /// For `confirmation`.
    Confirmation(ConfirmationOutcome),
    /// For `notification`, once its button was pressed.
    Notification(NotificationOutcome),
    /// For `secret`, once **Show** or **Copy** was pressed.
    Secret(SecretOutcome),
}

/// A core card's outcome read as its `kind` says, not by trying each shape in turn: two
/// outcomes may differ only by the values of one field (`choice`), so the order of
/// [`CardOutcome`]'s variants must not decide. A kind with no outcome of its own (a
/// plugin's) is read by shape.
pub(crate) fn outcome_of_kind(kind: &str, value: Value) -> Result<CardOutcome, serde_json::Error> {
    use serde_json::from_value as read;
    Ok(match kind {
        "question" => CardOutcome::Question(read(value)?),
        "confirmation" => CardOutcome::Confirmation(read(value)?),
        "notification" => CardOutcome::Notification(read(value)?),
        "secret" => CardOutcome::Secret(read(value)?),
        "add-plugin" => CardOutcome::AddPlugin(read(value)?),
        "link-mcp" => CardOutcome::LinkMcp(read(value)?),
        "agent-call" => CardOutcome::AgentCall(read(value)?),
        "lessons" => CardOutcome::Lessons(read(value)?),
        "permission-refused" => CardOutcome::PermissionRefused(read(value)?),
        "budget-paused" | "turn-failed" | "working-folder-failed" => {
            CardOutcome::Choice(read(value)?)
        }
        _ => read(value)?,
    })
}

/// `question` outcome: one answer per question, in order.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct QuestionOutcome {
    /// The answers.
    pub answers: Vec<QuestionAnswer>,
}

/// The answer to one question.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct QuestionAnswer {
    /// Index of the question, from 0.
    pub index: u32,
    /// Labels chosen.
    #[serde(default)]
    pub selected: Vec<String>,
    /// Text typed in "Other".
    #[serde(default)]
    pub other: Option<String>,
    /// Notes typed beside the answer.
    #[serde(default)]
    pub notes: Option<String>,
    /// The person dismissed this question.
    #[serde(default)]
    pub dismissed: bool,
    /// Images the person pasted or dropped into the answer's free text: attachments of this
    /// conversation uploaded alone (`attachment.add`), as a message's images are, in the order
    /// given. The model gets them with the tool result. Absent when there are none, and in
    /// every outcome saved before answers could carry them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(optional, as = "Option<Vec<AttachmentId>>")]
    pub attachments: Vec<AttachmentId>,
}

/// The outcome of a card answered by a button.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct ChoiceOutcome {
    /// The button.
    pub choice: Choice,
    /// The model switched to, for `switched` only (absent otherwise).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub model: Option<String>,
}

/// Buttons recorded in outcomes, named as the wiki's outcome values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Choice {
    /// `budget-paused`: **Continue once**.
    ContinuedOnce,
    /// `turn-failed`: **Retry**.
    Retried,
    /// `turn-failed` `interrupted`: **Resume**.
    Resumed,
    /// `working-folder-failed`: **Work in the workspace folder**, for this conversation only.
    /// (Its **Retry** is `retried`.)
    WorkspaceFolder,
    /// `turn-failed`: **Switch model**, then the call tried again on it; the outcome names
    /// the model.
    Switched,
    /// `turn-failed`: **Stop**. The card is `expired` as any card of a stopped turn; this
    /// outcome tells the person's **Stop** on the card from a stop or a restart that expired it
    /// (those leave no outcome).
    Stopped,
}

/// The person's answer to a card, sent with `card.answer`. **Stop** expires the card.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(
    tag = "kind",
    rename_all = "kebab-case",
    rename_all_fields = "camelCase"
)]
#[ts(export)]
pub enum CardAnswer {
    /// Answers to a `question` card, one per question.
    Question {
        /// The answers.
        answers: Vec<QuestionAnswer>,
    },
    /// A button of an `add-plugin` card.
    AddPlugin {
        /// **Add** or **Decline**.
        choice: AddChoice,
        /// The person's reason for a decline (optional; ignored on **Add**).
        #[serde(default)]
        #[ts(optional)]
        reason: Option<String>,
        /// On **Add** of a card whose plugin was not installed (`data.install`), required: the
        /// add plan (`plugin.addPlan`) the person confirmed once the install was done, which is
        /// what is granted; checked against the plan worked out again, as `plugin.add` checks
        /// it. Ignored otherwise: an installed plugin's card is its own plan.
        #[serde(default)]
        #[ts(optional)]
        plan: Option<AddPlan>,
        /// On **Add**: the items the person left unticked on the card, by plugin id (the
        /// plugin and those added with it). Each stays not listed: it is not granted, and a tool
        /// call that needs it is judged by the approval level. Each must be an item that plugin
        /// requests. Always sent by the shell; optional in TypeScript only so older callers type.
        #[serde(default)]
        #[ts(
            as = "Option<std::collections::BTreeMap<String, Vec<String>>>",
            optional
        )]
        declined: std::collections::BTreeMap<String, Vec<String>>,
    },
    /// A button of a `link-mcp` card. The link is built from the card's data and these
    /// fields, the person's; never from anything the agent sends.
    LinkMcp {
        /// **Link** (**Turn on here** for an `existing` link) or **Decline**.
        choice: LinkMcpChoice,
        /// The person's reason for a decline (optional, at most 1,000 characters; ignored on
        /// **Link**).
        #[serde(default)]
        #[ts(optional)]
        reason: Option<String>,
        /// On **Link** of a new link: the fields the person settled on the card (id, name,
        /// sign-in kind, header name, call timeout, the secret typed once), the same draft
        /// `mcp.test` takes. Its `url` must be the card's. Absent: the card's data as shown,
        /// with no secret. Never written back: the answer is not saved, only its outcome.
        #[serde(default, skip_serializing)]
        #[ts(optional)]
        draft: Option<LinkDraft>,
        /// On **Link** of a new link, required: the tools the person left ticked, by the name
        /// Papote offers them (`mcp.test`'s `tools[].name`). Ignored for an `existing` link.
        #[serde(default)]
        #[ts(optional)]
        tools: Option<Vec<String>>,
        /// The person ticked *Connect to <address> on this computer or my network*: required
        /// when the card's `local` is set, and for a `draft.localAddress` a **Test** asked to
        /// confirm.
        #[serde(default)]
        #[ts(as = "Option<bool>", optional)]
        local_confirmed: bool,
    },
    /// A button of a `budget-paused` card.
    BudgetPaused {
        /// The button.
        choice: BudgetChoice,
    },
    /// A button of a `turn-failed` card.
    TurnFailed {
        /// The button.
        choice: TurnFailedChoice,
        /// For `switch-model` only, optional: a provider of the chip's options, its model
        /// checked as `conversation.choose` checks it. Absent: the conversation's provider.
        #[serde(default)]
        #[ts(optional)]
        provider: Option<String>,
        /// For `switch-model` only, and required there: a model of that provider.
        #[serde(default)]
        #[ts(optional)]
        model: Option<String>,
    },
    /// A button of a `working-folder-failed` card.
    WorkingFolderFailed {
        /// The button.
        choice: WorkingFolderChoice,
    },
    /// A button of a `permission-refused` card; also its **Reload** once answered.
    PermissionRefused {
        /// The button.
        choice: PermissionChoice,
    },
    /// A button of a `confirmation` card.
    Confirmation {
        /// **Confirm** or **Decline**.
        choice: ConfirmChoice,
        /// The person's reason for a decline (optional, at most 1,000 characters; ignored on
        /// **Confirm**).
        #[serde(default)]
        #[ts(optional)]
        reason: Option<String>,
        /// What the person typed, for a card with `typeToConfirm`: a **Confirm** whose `typed`
        /// is not exactly that text is refused (`-32602`) and the card stays pending. Ignored
        /// on any other card and on **Decline**.
        #[serde(default)]
        #[ts(optional)]
        typed: Option<String>,
        /// On **Confirm** of a card with `choices`, required: the `id` of the choice pressed: a
        /// plugin's card, or the gate's card of `papote.run_trimmed`, whose choices are
        /// `allow-once`, `always-allow` (an allow row at the top of the conversation's level in
        /// its workspace) and `never` (the item joins the workspace's Always deny list; the call
        /// is refused). An id the card does not list, or a pick on a card without choices, is
        /// refused (`-32602`). Ignored on **Decline** (the card's **Cancel**).
        #[serde(default)]
        #[ts(optional)]
        pick: Option<String>,
        /// With `pick`, optional: the values of a dialog the choice opened (an end action's
        /// end dialog), by option id, strings or booleans, checked as `conversation.end` checks
        /// them and handed to the plugin with its answer. Refused without `pick`.
        #[serde(default)]
        #[ts(optional, type = "Record<string, string | boolean>")]
        options: Option<serde_json::Value>,
    },
    /// The person pressed a `notification` card's button: the shell ran its link or command
    /// and records it. The card waits for nobody; this only sets its outcome.
    Notification {},
    /// The buttons of a `lessons` card: one answer per lesson, in order (**Apply all** and
    /// **Skip all** send them all at once).
    Lessons {
        /// One per lesson.
        lessons: Vec<LessonAnswer>,
    },
}

/// Buttons of a `budget-paused` card with `scope: "turn"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum BudgetChoice {
    /// Allow another round of the same size.
    ContinueOnce,
    /// End the turn; the card expires.
    Stop,
}

/// Buttons of a `working-folder-failed` card. Stopping the turn expires the card, as for any.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum WorkingFolderChoice {
    /// Ask the filler to make the folder again, then start the turn.
    Retry,
    /// This conversation works in the workspace folder; the turn starts.
    WorkspaceFolder,
}

/// Buttons of a `turn-failed` card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum TurnFailedChoice {
    /// `interrupted` only: re-send from the last saved point.
    Resume,
    /// Other reasons but `context-full` (the same call would fail again): try the call again.
    Retry,
    /// Other reasons than `interrupted`: set the conversation's model (checked as
    /// `conversation.choose` checks it), then try the call again on it. On `context-full` it is
    /// taken whatever the model: the core does not know context windows yet.
    SwitchModel,
    /// End the turn; the card expires with the outcome `stopped`.
    Stop,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // a broken test setup panics: that is a failing test
mod tests {
    use super::*;
    use crate::call_agent::AgentCallEnd;
    use crate::confirm::ConfirmDecision;
    use crate::plugin::refused::RefusedChoice;
    use crate::propose::AddDecision;
    use serde_json::json;

    /// An outcome saved before answers carried attachments reads back; one with none is saved
    /// as before; one with some keeps them in order.
    #[test]
    fn a_question_answer_reads_old_outcomes_and_keeps_attachments() {
        let old = json!({ "answers": [{ "index": 0, "selected": ["A"], "dismissed": false }] });
        let read = outcome_of_kind("question", old.clone()).unwrap();
        assert_eq!(
            serde_json::to_value(&read).unwrap()["answers"][0].get("attachments"),
            None
        );
        let id = AttachmentId::parse(&format!("a_{:026}", 7)).unwrap();
        let with = json!({ "answers": [{ "index": 0, "attachments": [id.clone()] }] });
        let CardOutcome::Question(o) = outcome_of_kind("question", with.clone()).unwrap() else {
            panic!("not a question outcome");
        };
        assert_eq!(o.answers[0].attachments, vec![id]);
        assert_eq!(
            serde_json::to_value(&o).unwrap()["answers"][0]["attachments"],
            with["answers"][0]["attachments"]
        );
    }

    /// Every core kind's outcome, as saved, reads back as itself from a card of that kind.
    #[test]
    fn each_outcome_reads_back_by_its_cards_kind() {
        let choice = |choice| {
            CardOutcome::Choice(ChoiceOutcome {
                choice,
                model: None,
            })
        };
        let cases = [
            (
                "question",
                CardOutcome::Question(QuestionOutcome { answers: vec![] }),
            ),
            ("budget-paused", choice(Choice::ContinuedOnce)),
            ("turn-failed", choice(Choice::Stopped)),
            ("working-folder-failed", choice(Choice::WorkspaceFolder)),
            (
                "confirmation",
                CardOutcome::Confirmation(ConfirmationOutcome::of(
                    ConfirmDecision::Declined,
                    Some("no".into()),
                )),
            ),
            (
                "add-plugin",
                CardOutcome::AddPlugin(AddPluginOutcome {
                    decision: AddDecision::Added,
                    reason: None,
                    also_added: vec![],
                }),
            ),
            (
                "link-mcp",
                CardOutcome::LinkMcp(LinkMcpOutcome {
                    decision: crate::link_mcp::LinkMcpDecision::Declined,
                    reason: Some("no".into()),
                    tools: vec![],
                }),
            ),
            (
                "permission-refused",
                CardOutcome::PermissionRefused(PermissionRefusedOutcome {
                    choice: RefusedChoice::Refused,
                    reload: None,
                }),
            ),
            (
                "agent-call",
                CardOutcome::AgentCall(AgentCallOutcome {
                    outcome: AgentCallEnd::Stopped,
                }),
            ),
            (
                "lessons",
                CardOutcome::Lessons(LessonsOutcome { lessons: vec![] }),
            ),
            (
                "notification",
                CardOutcome::Notification(NotificationOutcome { pressed: true }),
            ),
            (
                "secret",
                CardOutcome::Secret(SecretOutcome {
                    shown: true,
                    copied: false,
                }),
            ),
        ];
        for (kind, outcome) in cases {
            let saved = serde_json::to_value(&outcome).unwrap();
            assert_eq!(outcome_of_kind(kind, saved).unwrap(), outcome, "{kind}");
        }
        // A kind that is not the core's own is read by shape.
        let shaped = outcome_of_kind("todo-done", json!({ "pressed": true })).unwrap();
        assert_eq!(
            shaped,
            CardOutcome::Notification(NotificationOutcome { pressed: true })
        );
        // A core kind refuses another kind's outcome.
        assert!(outcome_of_kind("question", json!({ "pressed": true })).is_err());
    }
}
