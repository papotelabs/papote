//! What the person answers to a card (`card.answer`) and what is saved of it (the outcome).
//!
//! Re-exported by [`crate::card`], where the records live.

use crate::call_agent::AgentCallOutcome;
use crate::confirm::{ConfirmChoice, ConfirmationOutcome};
use crate::learn::lesson::{LessonAnswer, LessonsOutcome};
use crate::notify::NotificationOutcome;
use crate::plugin::added::AddPlan;
use crate::plugin::refused::{PermissionChoice, PermissionRefusedOutcome};
use crate::propose::{AddChoice, AddPluginOutcome};
use crate::show_secret::SecretOutcome;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// What the person chose, saved when the card leaves `pending`.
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
    /// For `permission-refused`.
    PermissionRefused(PermissionRefusedOutcome),
    /// For `confirmation`.
    Confirmation(ConfirmationOutcome),
    /// For `notification`, once its button was pressed.
    Notification(NotificationOutcome),
    /// For `secret`, once **Show** or **Copy** was pressed.
    Secret(SecretOutcome),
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
