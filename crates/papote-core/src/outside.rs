//! The **outside agent** port: a provider that runs the whole turn itself (Claude Code), not
//! one model call (wiki: Claude Code provider, Agent protocol › Who runs the loop).
//!
//! The engine hands the agent a **segment** (one run of its process: from the person's message,
//! or from a resume, to the next end) and reads back a stream of [`SegmentEvent`]s. Papote keeps
//! what is the core's: the history (built from the stream, saved after each step and result),
//! every tool (the agent asks for a call with a [`ToolRequest`] and the engine runs it through
//! its own gates), the cards, the caps, Stop and Resume. Dropping the stream ends the segment:
//! the adapter kills the process tree.

use crate::attachment::ImageMime;
use crate::choice::Effort;
use crate::ids::{ConversationId, MessageId, RunId, ToolCallId};
use crate::provider::{ProviderError, ProviderEvent, ToolSpec};
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// How a segment reaches the agent's own session of the conversation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionStart {
    /// A session Papote chose and saved on the conversation before the start.
    New(String),
    /// A session an earlier segment started.
    Resume(String),
}

impl SessionStart {
    /// The session id, either way.
    pub fn id(&self) -> &str {
        match self {
            SessionStart::New(id) | SessionStart::Resume(id) => id,
        }
    }
}

/// What the engine hands an outside agent for one segment.
#[derive(Debug, Clone, PartialEq)]
pub struct SegmentRequest {
    /// The turn, for the adapter's own names (the endpoint's path, the config file).
    pub run: RunId,
    /// The conversation, for the files the adapter keeps per conversation (Claude Code's
    /// temporary folder), which [`OutsideAgent::forget_conversation`] removes at the purge.
    pub conversation: ConversationId,
    /// The agent that runs the segment (`assistant`, `rust.writer`): the called agent for a
    /// nested run, the conversation's for a call beside the turns. A session resumed under
    /// another name was handed off: an adapter that keeps what a session started with (Claude
    /// Code's, to keep its prompt cache) starts over then.
    pub agent: String,
    /// The conversation's model id at this provider (`default`, `haiku`, a `claude-…` id).
    pub model: String,
    /// The effort, already dropped by the engine for a model that takes none.
    pub effort: Option<Effort>,
    /// Papote's instructions: the agent's own are replaced, never added to. A resumed session
    /// may be sent the ones it started with instead, with what changed told in `prompt`, by an
    /// adapter that keeps its prompt cache that way (Claude Code's).
    pub system: String,
    /// What the agent reads as the person's message: a resume note, a transcript, the text.
    /// Never an argument of a process (process lists show arguments).
    pub prompt: String,
    /// The images of the person's new message, in its order, for an agent whose model reads
    /// images; empty otherwise, and once its session has the message. Earlier images are not
    /// resent: a resumed session holds them, and a transcript names them in `prompt`.
    pub images: Vec<SegmentImage>,
    /// The session to start or resume.
    pub session: SessionStart,
    /// The conversation's working folder, else its workspace's; `None`: the adapter's scratch
    /// folder, never the person's home.
    pub working_folder: Option<String>,
    /// Papote's tools for this segment, fixed until it ends; wire names (`files__read`).
    pub tools: Vec<ToolSpec>,
    /// What the turn may still spend, in millionths of a US dollar: the agent's own backstop.
    /// `None`: the turn has no cost cap, so the agent gets no backstop.
    pub budget_micros: Option<u64>,
    /// The start and idle timeouts and the process count, from the conversation's workspace
    /// settings; an adapter with no such limits ignores them.
    pub limits: crate::claude_limits::SegmentLimits,
    /// Where the adapter says that this start waits for a process slot, so the conversation
    /// shows it; an adapter with no slots ignores it.
    pub slot_wait: crate::slot_wait::SlotWait,
    /// The conversation is secret ([`crate::conversation::Conversation::secret`]): the agent
    /// keeps no session file of the segment (it is never resumed, so `session` is
    /// [`SessionStart::New`] and `prompt` holds the whole history), and an adapter that cannot
    /// run so refuses it ([`OutsideAgent::keeps_no_session`]).
    pub secret: bool,
}

/// An image handed to an outside agent with the prompt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SegmentImage {
    /// Its type, read from its bytes when it was attached.
    pub mime: ImageMime,
    /// Its bytes.
    pub data: Vec<u8>,
}

/// One window of the plan's usage, as the agent reports it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanWindow {
    /// Share used, 0 to 1.
    pub utilization: f64,
    /// When the window resets, in Unix seconds; `null` when not said.
    #[ts(type = "number | null")]
    pub resets_at: Option<u64>,
}

impl PlanWindow {
    /// How much the window's usage rose from the reading `self` to the later one `after`, in
    /// millionths of a percent point of the window (5 % is `5_000_000`, the scale of a cost cap
    /// in millionths of a dollar), never negative.
    ///
    /// A window that reset between the two readings (`resetsAt` changed, or the utilization
    /// fell) counts `after`'s usage alone: what was used in the old window after `self`'s
    /// reading is unknown, and `1 - self.utilization` is the part left unused, not used, so
    /// adding it would overstate the turn. The count is then a lower bound.
    pub fn rise_micros(&self, after: &PlanWindow) -> u64 {
        let reset = after.utilization < self.utilization
            || matches!((self.resets_at, after.resets_at), (Some(a), Some(b)) if a != b);
        let share = if reset {
            after.utilization
        } else {
            after.utilization - self.utilization
        };
        // Utilization is 0 to 1: a percent is 100 times it, in millionths 1e8 times.
        let micros = (share * 100_000_000.0).round();
        if micros.is_finite() && micros > 0.0 {
            micros as u64
        } else {
            0
        }
    }
}

/// The subscription's usage, from the agent's rate-limit reports: the chip's panel shows it
/// ("Plan: 5-hour window 53 %, resets 18:30 · 7-day 15 %").
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PlanUsage {
    /// `allowed` while turns may run (`allowed_warning` near a limit); `rejected` is a limit.
    pub status: String,
    /// The window the status is about (`five_hour`, `seven_day`), when said.
    pub limit_type: Option<String>,
    /// When that window resets, in Unix seconds.
    #[ts(type = "number | null")]
    pub resets_at: Option<u64>,
    /// The five-hour window.
    pub five_hour: Option<PlanWindow>,
    /// The seven-day window.
    pub seven_day: Option<PlanWindow>,
    /// The seven-day window counting paid extra usage (the CLI's `seven_day_overage_included`).
    /// Left out of the JSON when absent, so a report saved before the field existed still loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub seven_day_overage: Option<PlanWindow>,
    /// The seven-day windows of single models, by the model's name as the agent wrote it
    /// (`fable` for a `seven_day_fable` window). `None` when the report has none; left out
    /// of the JSON then, so a report saved before the field existed still loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub models: Option<std::collections::BTreeMap<String, PlanWindow>>,
    /// Paid extra usage is being used.
    pub using_overage: bool,
    /// When the core saved this report, from its clock: the plugins' `claude.status` answers
    /// the latest across conversations. `None` on a report as the agent sent it (the engine
    /// sets it on save) and on one saved before the field existed, which still loads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub reported_at: Option<crate::time::Timestamp>,
}

impl PlanUsage {
    /// Takes from `older` every window this report lacks (`five_hour`, `seven_day`,
    /// `seven_day_overage`, each key of `models`); windows present here win. The CLI reports
    /// one window per event, so a report alone would lose the others. Status, limit type,
    /// reset, `using_overage` and `reported_at` stay this report's.
    ///
    /// Reports saved before `seven_day_overage` existed hold that window as a model named
    /// `overage_included`: it is moved out of `models` into `seven_day_overage` (when that is
    /// still empty) and dropped otherwise. `models` is `None` when no model is left.
    pub fn fill_from(&mut self, older: &PlanUsage) {
        if self.five_hour.is_none() {
            self.five_hour.clone_from(&older.five_hour);
        }
        if self.seven_day.is_none() {
            self.seven_day.clone_from(&older.seven_day);
        }
        if self.seven_day_overage.is_none() {
            self.seven_day_overage.clone_from(&older.seven_day_overage);
        }
        if let Some(old_models) = &older.models {
            let models = self.models.get_or_insert_with(Default::default);
            for (name, window) in old_models {
                models.entry(name.clone()).or_insert_with(|| window.clone());
            }
        }
        if let Some(models) = &mut self.models {
            if let Some(overage) = models.remove(OLD_OVERAGE_MODEL) {
                self.seven_day_overage.get_or_insert(overage);
            }
            if models.is_empty() {
                self.models = None;
            }
        }
    }
}

/// The model name under which reports saved before `PlanUsage::seven_day_overage` existed hold
/// the overage window (from the CLI's `seven_day_overage_included`).
const OLD_OVERAGE_MODEL: &str = "overage_included";

/// A conversation's session at an outside agent, saved on the conversation before the agent
/// starts so a crash cannot lose the link.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OutsideSession {
    /// The provider whose session it is (`claude-code`).
    pub provider: String,
    /// The agent's session id (a UUID for Claude Code).
    pub session_id: String,
    /// The model that ran the last segment, as the agent named it (`claude-opus-5-5`): the
    /// shell's notice line "Claude Code ran …" when it differs from the one before.
    #[serde(default)]
    pub model: Option<String>,
    /// The last message of Papote's record the session has seen; what follows it (turns run
    /// on another provider meanwhile) is sent as a transcript on the next segment.
    #[serde(default)]
    pub synced: Option<MessageId>,
    /// The plan's usage as last reported.
    #[serde(default)]
    pub plan: Option<PlanUsage>,
    /// What the conversation's turns on the subscription used of the plan's five-hour window,
    /// in millionths of a percent point (5 % is `5_000_000`): the sum of those turns'
    /// `planMicros`. Kept apart from `Conversation::cost_micros`, which also holds those turns'
    /// estimated dollars ([`Self::plan_cost_micros`]): a view shows a subscription's share as a
    /// percent and the rest as dollars, never the two added.
    #[serde(default)]
    #[ts(type = "number")]
    pub plan_micros: u64,
    /// The part of `Conversation::cost_micros` those turns on the subscription account for, in
    /// millionths of a US dollar: an estimate at list price, not money spent. What the
    /// conversation spent in dollars is `costMicros - planCostMicros`.
    #[serde(default)]
    #[ts(type = "number")]
    pub plan_cost_micros: u64,
    /// The latest notice of the running turn ("Claude Code is retrying: overloaded"); cleared
    /// when a segment starts.
    #[serde(default)]
    pub notice: Option<String>,
}

/// Where the engine sends the result of a call the agent asked for. Dropped unsent when the
/// engine holds the result (a card waits, the cap is reached) and ends the segment.
pub trait ToolReply: Send {
    /// Sends the call's result to the agent.
    fn send(self: Box<Self>, answer: ToolAnswer);
}

/// A call's result as the agent is sent it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToolAnswer {
    /// Its text; for a model that reads no image, with a line naming each of the result's
    /// images ([`crate::message::ToolImage::not_sent`]).
    pub content: String,
    /// Marks a failure.
    pub is_error: bool,
    /// The images the tool returned, with their bytes, for a model that reads images.
    pub images: Vec<SegmentImage>,
}

impl ToolAnswer {
    /// A result of text alone.
    pub fn text(content: impl Into<String>, is_error: bool) -> Self {
        Self {
            content: content.into(),
            is_error,
            images: Vec::new(),
        }
    }
}

/// The agent asks Papote to run a tool call it announced in the stream (a
/// [`ProviderEvent::ToolCall`] with the same id came first: the adapter guarantees it).
pub struct ToolRequest {
    /// The call, as announced.
    pub call_id: ToolCallId,
    /// Where its result goes.
    pub reply: Box<dyn ToolReply>,
}

impl std::fmt::Debug for ToolRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ToolRequest")
            .field("call_id", &self.call_id)
            .finish_non_exhaustive()
    }
}

/// What a segment reports, in order.
#[derive(Debug)]
pub enum SegmentEvent {
    /// The agent started: its session and the model that runs.
    Started {
        /// The session id it runs under.
        session_id: String,
        /// The model that runs (`claude-opus-5-5`).
        model: String,
    },
    /// A model call began: a new step (the steps cap counts it).
    StepStarted,
    /// Part of the step's answer: text, reasoning, a whole tool call (wire name), or the
    /// step's usage.
    Model(ProviderEvent),
    /// The step's answer is whole: its cost is counted and the cap checked.
    StepEnded,
    /// The agent asks for a tool call's result.
    ToolRequest(ToolRequest),
    /// A result the agent made itself for a call that never reached Papote (it refused the
    /// input): used only when Papote holds none for that call.
    ToolResult {
        /// The call.
        call_id: ToolCallId,
        /// Its result text.
        content: String,
        /// Marks a failure.
        is_error: bool,
    },
    /// A line for the person (a retry), shown, never a card.
    Notice(String),
    /// The plan's usage.
    Plan(PlanUsage),
    /// The size of the running model's context window, in tokens, as the agent reports it
    /// (Claude Code's `result.modelUsage.<model>.contextWindow`).
    ContextWindow(u64),
    /// The message the agent predicts the person will send next (Claude Code's
    /// `prompt_suggestion`): kept on the conversation once the turn ends well.
    Suggestion(String),
    /// The agent's own cost of the model calls it made since its last such event, or since
    /// the segment started (Claude Code's `result.model_usage_since_last_result`): it replaces
    /// Papote's estimate of the same steps in the turn and the conversation, lower or higher.
    /// Given before the event that follows the agent's result ([`SegmentEvent::Finished`],
    /// [`SegmentEvent::BudgetReached`], a failure). A segment Papote ends itself (a card that
    /// waits, Stop, the cap at a step's end) reports none: its estimate stands.
    Cost {
        /// What those calls cost, in millionths of a US dollar.
        micros: u64,
    },
    /// The session to resume no longer exists at the agent: the engine starts a new one.
    SessionLost,
    /// The agent stopped itself at the cost allowance it was given: read as the turn's cost
    /// cap.
    BudgetReached,
    /// The agent read the next message handed to its [`SegmentInbox`], in the order they were
    /// handed: the engine records it as read at this point.
    UserMessageRead,
    /// The segment ended normally: the turn is over.
    Finished,
}

/// Where a running segment takes the person's messages sent while it runs (Claude Code reads
/// them between two steps of the same turn). Each one the agent reads is reported, in order,
/// by [`SegmentEvent::UserMessageRead`]; one never reported was not read.
pub trait SegmentInbox: Send + Sync {
    /// Hands the agent a message of the person: its text, then its images (empty for a model
    /// that reads none, its text then naming them). An error when the segment no longer
    /// takes any (it is ending): the message was not handed.
    fn send(&self, text: String, images: Vec<SegmentImage>) -> Result<(), ProviderError>;
}

/// The events of one segment. Dropping it ends the segment and its process.
#[async_trait]
pub trait SegmentStream: Send {
    /// The next event; `None` once over (after [`SegmentEvent::Finished`] or an error).
    /// The engine may leave a call unpolled for a while (it hands a message over to the
    /// inbox) and poll the same call again after.
    async fn next_event(&mut self) -> Option<Result<SegmentEvent, ProviderError>>;

    /// Where to hand the person's messages while the segment runs; `None` (the default) for
    /// an agent that takes none: they wait for its next segment.
    fn inbox(&self) -> Option<std::sync::Arc<dyn SegmentInbox>> {
        None
    }
}

/// A provider that runs whole turns. Reached through [`crate::provider::Provider::outside`].
#[async_trait]
pub trait OutsideAgent: Send + Sync {
    /// A fresh session id for a conversation's first segment.
    fn new_session_id(&self) -> String;
    /// Whether the agent can run a segment without keeping a session file on disk
    /// ([`SegmentRequest::secret`]). A secret conversation never runs on an agent that cannot:
    /// the engine refuses it rather than leave the conversation in the agent's own files.
    fn keeps_no_session(&self) -> bool {
        false
    }
    /// Starts a segment. May wait for a free slot (a cap on conversations running at once),
    /// saying so on the request's [`SegmentRequest::slot_wait`]; a segment of a conversation
    /// that already holds one (a nested run) shares it.
    async fn start(&self, request: SegmentRequest)
    -> Result<Box<dyn SegmentStream>, ProviderError>;
    /// Removes what the agent keeps of conversation `conv` outside Papote's store (Claude
    /// Code's copies of its images), called once the conversation is purged: never before, so
    /// an Undo finds it whole. It cannot fail the purge: the adapter logs what it could not
    /// remove and leaves it to its own sweep at the next start.
    async fn forget_conversation(&self, _conv: &ConversationId) {}
    /// Has the agent compact its own session of a conversation (Claude Code's `/compact`), on
    /// the person's turn. `Ok(None)`: it cannot, or the session did not compact; the engine
    /// then summarises with Papote's own compaction.
    async fn compact_session(
        &self,
        _request: CompactRequest,
    ) -> Result<Option<NativeCompaction>, ProviderError> {
        Ok(None)
    }
}

/// What the engine hands an outside agent to compact its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompactRequest {
    /// The conversation, for the adapter's files.
    pub conversation: ConversationId,
    /// The session to compact.
    pub session: String,
    /// The conversation's model id at this provider.
    pub model: String,
    /// The folder its segments run in: a session is found from it.
    pub working_folder: Option<String>,
    /// The workspace's limits; the process count applies to the compaction's process too.
    pub limits: crate::claude_limits::SegmentLimits,
    /// Where the adapter says that the compaction waits for a process slot, as a segment's
    /// start does ([`SegmentRequest::slot_wait`]).
    pub slot_wait: crate::slot_wait::SlotWait,
}

/// What an outside agent's own compaction reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NativeCompaction {
    /// The context's size before, in tokens, when it said.
    pub tokens_before: Option<u64>,
    /// What it cost, in millionths of a US dollar, as the agent estimated it.
    pub cost_micros: u64,
}
