//! Workspaces, conversations and turns: the records the loop moves between states.

use crate::choice::{ASSISTANT, ApprovalMode, Choice, Effort};
use crate::ids::{ConversationId, MessageId, RunId, ToolCallId, WorkspaceSlug};
use crate::time::Timestamp;
use crate::workspace_avatar::WorkspaceAvatar;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The settings of a workspace and their patch.
#[path = "conversation_settings.rs"]
mod settings;
pub use settings::*;

/// A workspace: a name, its settings and, once set, its folder on this machine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Workspace {
    /// Its slug, as in `/w/<slug>`.
    pub slug: WorkspaceSlug,
    /// Its display name.
    pub name: String,
    /// Its settings.
    pub settings: WorkspaceSettings,
    /// Its folder on this machine: an absolute path to an existing folder when set (checked
    /// by the server then, not when read: it may have gone since). `${workspace}` of a wasm
    /// plugin's grant resolves to it; `null` until the person sets one, and a plugin whose
    /// grant names `${workspace}` then fails to start, saying to set it. Changed with
    /// `settings.set` (`settings.folder`). Text, as a grant records paths. Rows written
    /// before it existed load as `null`.
    #[serde(default)]
    pub folder: Option<String>,
    /// Its own avatar, picked in Settings › This workspace: a figure in a colouring, or an
    /// image (checked by [`WorkspaceAvatar::validate`]). `null`: the face the shell derives
    /// from the slug. Changed with `settings.set` (`settings.avatar`). Rows written before it
    /// existed load as `null`.
    #[serde(default)]
    pub avatar: Option<WorkspaceAvatar>,
}

/// What a conversation is waiting for, readable without colour (`◐`, `⏸`, `↩`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum ConversationState {
    /// Nothing running; the person may write.
    YourTurn,
    /// A turn is running.
    Working,
    /// A turn waits on a card the person must answer.
    NeedsYou,
    /// A turn was cut off by a restart or a crash; its `turn-failed` card offers Resume and Stop.
    Interrupted,
    /// The person marked it done (`conversation.setState`): nothing is left for them. Only
    /// the person sets it, or an agent given `papote.set_conversation_state` for another
    /// conversation; never the engine by itself. A message sent to it resumes it like one
    /// sent on `your-turn`.
    Done,
    /// Closed: by `papote.close` when the turn that called it completed, by the person
    /// (`conversation.setState`), or by an agent for another conversation
    /// (`papote.close_conversation`, `papote.set_conversation_state`). Nothing is sent to it
    /// until it is reopened (back to `your-turn`).
    Ended,
}

/// A conversation's header: everything but its messages and cards.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Conversation {
    /// Its id.
    pub id: ConversationId,
    /// The workspace it lives in; `null` for a conversation outside any workspace, started
    /// from Home. The person changes it only from `null` to a workspace (`conversation.move`),
    /// never to another workspace; it goes back to `null` only when its workspace is deleted
    /// (`workspace.delete`).
    pub workspace: Option<WorkspaceSlug>,
    /// Its title; empty until the first message, then set from it or by `papote.rename`.
    pub title: String,
    /// Its tags, at most 12, lower case, without spaces, in the order added (`papote.tag`).
    /// Rows written before tags existed load with none.
    #[serde(default)]
    pub tags: Vec<String>,
    /// What plugins attached to it ([`crate::conversation_meta`]): a pull request's pill, in
    /// the order set. Kept by the store apart from the header's other fields: a header saved
    /// with other items does not change them, only [`crate::store::ChangeSet::conversation_meta`]
    /// does. Rows written before it existed load none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<crate::conversation_meta::MetaItem>>", optional)]
    pub meta: Vec<crate::conversation_meta::MetaItem>,
    /// What it waits for.
    pub state: ConversationState,
    /// The agent that runs it (`assistant`). Changed with `conversation.choose`, like the
    /// three below. A turn running then takes a new model or effort of the same agent and
    /// provider at its next model call, on Papote's own loop; anything else from the next turn
    /// (`conversation.choose` answers which).
    #[serde(default = "assistant")]
    pub agent: String,
    /// The provider it runs on (e.g. `anthropic`).
    pub provider: String,
    /// The model it runs on.
    pub model: String,
    /// The effort asked of the model; `null`: the provider's default. Kept when the model
    /// takes none, but then not sent.
    #[serde(default)]
    pub effort: Option<Effort>,
    /// The id of its approval level (the PAME panel's Approval entry), which judges its tool
    /// calls and commands; an id no level has any more reads as `important-only`.
    /// Changed with `conversation.choose` like the four above; a turn running then judges its
    /// next tool call, program, host or grant by the new level. Rows
    /// written before it existed load the default, `important-only`.
    #[serde(default)]
    pub approval_mode: ApprovalMode,
    /// Whether the person set the provider or model on this conversation themselves; when
    /// not, switching agent gives the new agent's model. Rows written before it load `false`.
    #[serde(default)]
    pub model_chosen: bool,
    /// Whether the person set the effort themselves; same meaning as `model_chosen`.
    #[serde(default)]
    pub effort_chosen: bool,
    /// Total spent, in millionths of a US dollar. On an outside agent (Claude Code) an estimate
    /// at list price: the plan covers it.
    #[ts(type = "number")]
    pub cost_micros: u64,
    /// How many messages it holds: the entries of `messages` in its `conversation/<id>`
    /// snapshot (every role and status), so a list or an opening view can say how long it is
    /// before loading them. The store keeps it exact on every commit (migration 16 counted
    /// the rows written before it existed); a published header may lag by the message of a
    /// step under way, until the step ends.
    #[serde(default)]
    pub message_count: u32,
    /// Its session at an outside agent (Claude Code), once one ran it; kept when the
    /// conversation moves to another provider, so a move back resumes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub outside_session: Option<Box<crate::outside::OutsideSession>>,
    /// The message the provider predicts the person will send next (Claude Code's
    /// `prompt_suggestion`), set when a turn ends well and cleared when the person sends one.
    /// The shell offers it above the composer; `None` when the provider gave none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub next_message: Option<String>,
    /// Its compactions, oldest first (the person's **Compact**, `conversation.compact`): the
    /// model's view starts from the latest. Rows written before it existed load none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<Compaction>>", optional)]
    pub compactions: Vec<Compaction>,
    /// The size of its context after the latest model call, in tokens (what that call read
    /// and wrote), shown in the conversation's head; `None` until a call reports its usage.
    /// Rows written before it existed load none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub context_tokens: Option<u64>,
    /// The size of the model's context window, in tokens, as the provider last reported it
    /// (Claude Code's `result.modelUsage.<model>.contextWindow`); the head shows
    /// `context_tokens` as a share of it. `None` while no provider reported one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(type = "number", optional)]
    pub context_window: Option<u64>,
    /// A teacher's conversation (`conversation.learn`): the conversations the person selected
    /// for it, the only ones `papote.read_conversation` reads. The core holds the list, not
    /// the teacher's prompt. Empty for any other conversation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<ConversationId>>", optional)]
    pub learning_from: Vec<ConversationId>,
    /// The changes made to its tools while it ran, oldest first: what an agent added with
    /// `papote.request_tool` and what the person added or removed
    /// ([`crate::conversation_tools`]). Read at every step on top of the agent's file. Rows
    /// written before it existed load none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<crate::conversation_tools::ToolChange>>", optional)]
    pub tool_changes: Vec<crate::conversation_tools::ToolChange>,
    /// Whether it is to work in a folder of its own, made by the plugin filling
    /// `conversation.workingFolder` before its first turn: the choice at the start, from
    /// `conversation.create`'s `ownWorkingFolder` or the workspace's default, `false` without a
    /// filler. Cleared when the person picks **Work in the workspace folder** on a
    /// `working-folder-failed` card. Rows written before it existed load `false`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub own_working_folder: bool,
    /// Its working folder once made (or found again): saved with the conversation, so it stays
    /// its root if the filler is later removed. Absent: it works in the workspace folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(as = "Option<WorkingFolder>", optional)]
    pub working_folder: Option<Box<WorkingFolder>>,
    /// The plugin that made it: it proposed it (`conversation.propose`, from its backend or a
    /// view), with the task unsent in its composer, which the shell says; or a view had it
    /// started after the person's go-ahead (`conversation.start`), the task sent at once, so
    /// nothing is left unsent to say. Absent for any other conversation; rows written before it
    /// existed load none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub proposed_by: Option<crate::plugin::names::PluginId>,
    /// The agent that prepared it (`papote.call_agent` in mode `new`), with the task unsent in
    /// its composer: the shell shows it for review. Kept once the task is sent. Absent for any
    /// other conversation; rows written before it existed load none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub prepared_by: Option<PreparedBy>,
    /// The agents whose tools bound this conversation's, for good and across all its turns,
    /// first first: the agent that made it (`papote.call_agent` in mode `new` or `start`) and
    /// each agent a handoff left, each with the tools it had then (its own and those of every
    /// agent bounding it: a nested run's callers, the conversation's own agent), recorded when
    /// the bound was set. Whatever agent runs a turn here is offered only the tools each of
    /// them allows too (`Engine::turn_agent`), so a conversation never gets a tool its caller
    /// lacked, and an agent file edited later never widens it. Absent: unbound.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[ts(as = "Option<Vec<crate::tool_bound::BoundAgent>>", optional)]
    pub tool_bound: Vec<crate::tool_bound::BoundAgent>,
    /// The automation it is a run of (wiki: Automated notes › A run): a **hidden**
    /// conversation, holding one unattended turn. It is in no list (the `conversations` and
    /// `workspace/<slug>` topics, the stores' listings, the bell) and is read through
    /// `conversation/<id>` alone, read only. Absent for every other conversation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub automation: Option<crate::automation::AutomationTag>,
    /// When its start began to wait for a process slot (`claudeMaxProcesses`), while it waits:
    /// its `state` stays `working`, and the shell says it waits for a place rather than
    /// thinks. Absent when it does not wait. Set by the engine on the copies it publishes and
    /// its snapshots only ([`crate::engine::Engine`] keeps it in memory): never saved, so
    /// none is left after a restart, and `updated_at` does not change with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub waiting_for_place_since: Option<Timestamp>,
    /// When it was created.
    pub created_at: Timestamp,
    /// When it last changed.
    pub updated_at: Timestamp,
}

/// A conversation's own working folder, as the filler of `conversation.workingFolder` made it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkingFolder {
    /// The plugin that made it (the filler then).
    pub plugin: String,
    /// Relative to the workspace folder, `/`-separated, never absolute, never leaving it.
    pub path: String,
    /// The header chip's text.
    pub label: String,
    /// Short Markdown for the chip's popover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub details: Option<String>,
}

/// Who prepared a conversation with `papote.call_agent` in mode `new`. Its agent, provider,
/// model, effort and approval level are the conversation's own, and the task is its
/// `nextMessage`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct PreparedBy {
    /// The conversation whose turn made the call.
    pub conversation: ConversationId,
    /// The agent that made the call: that conversation's, or the called agent of a nested run.
    pub agent: String,
    /// Whether it works in a folder made for another conversation, which that one may end (the
    /// call's `workingFolder: "caller"`, the caller owning its folder or sharing it itself): its
    /// `workingFolder` is then a copy of the caller's, which it does not own (`ownWorkingFolder`
    /// is absent), so it never makes one and cannot end it, and each of its turns first checks
    /// that a conversation still owns the folder. `false` when the caller had no folder, or one
    /// a plugin proposed it in (copied too, with no owner to check), and once this
    /// conversation left the folder for the workspace's.
    pub shared_folder: bool,
    /// Whether the call was mode `start`: the task was sent at once and a turn runs in the
    /// background, on the caller's budget pool ([`Turn::pool`]). `false` for a conversation
    /// only prepared (mode `new`), which the person sends. `conversation` is this one's parent
    /// in the spawn tree either way; only a started one is the caller's to control
    /// (`papote.wait_conversation`, `papote.stop_conversation`, `papote.close_conversation`,
    /// `papote.send_message` with no card).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    #[ts(as = "Option<bool>", optional)]
    pub started: bool,
}

/// Where a conversation an agent prepared is to work, as the person picks it in its review
/// before the task is sent (`conversation.setWorkPlace`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum WorkPlace {
    /// The workspace folder.
    Workspace,
    /// A folder of its own, made by the filler of `conversation.workingFolder` before its first
    /// turn (the shell's `own-pending` until then).
    Own,
    /// The folder of the conversation that prepared it, which it does not own (as
    /// `papote.call_agent`'s `workingFolder: "caller"` gives it).
    Shared,
}

/// Who shrank the model's view in a compaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum CompactedBy {
    /// Papote summarised the messages up to `upTo`; the summary replaces them in what the
    /// model is sent (and an outside agent's session starts afresh from it).
    Papote,
    /// The provider compacted its own session (Claude Code's `/compact`); Papote's view of
    /// the history is unchanged.
    Provider,
}

/// One compaction of a conversation (wiki: Agent protocol › Compaction). The person keeps
/// seeing every message; the shell draws a "Compacted here" divider after `upTo`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct Compaction {
    /// The last message it covers.
    pub up_to: MessageId,
    /// Who compacted.
    pub by: CompactedBy,
    /// The summary that stands for the messages up to `upTo`; `null` when the provider
    /// compacted its own session and gave none.
    #[serde(default)]
    pub summary: Option<String>,
    /// The model that did it, `provider/model`.
    pub model: String,
    /// The context's size before, in tokens, when known.
    #[serde(default)]
    #[ts(type = "number | null")]
    pub tokens_before: Option<u64>,
    /// Its cost, in millionths of a US dollar (an estimate on an outside agent).
    #[ts(type = "number")]
    pub cost_micros: u64,
    /// When it was made.
    pub at: Timestamp,
}

fn assistant() -> String {
    ASSISTANT.to_owned()
}

impl Conversation {
    /// Its agent, provider, model and effort.
    pub fn choice(&self) -> Choice {
        Choice {
            agent: self.agent.clone(),
            provider: self.provider.clone(),
            model: self.model.clone(),
            effort: self.effort,
            approval_mode: self.approval_mode.clone(),
            model_chosen: self.model_chosen,
            effort_chosen: self.effort_chosen,
        }
    }

    /// Sets its agent, provider, model, effort and approval mode.
    pub fn set_choice(&mut self, choice: Choice) {
        self.agent = choice.agent;
        self.provider = choice.provider;
        self.model = choice.model;
        self.effort = choice.effort;
        self.approval_mode = choice.approval_mode;
        self.model_chosen = choice.model_chosen;
        self.effort_chosen = choice.effort_chosen;
    }

    /// Whether the working folder it has is its own: made for it by the filler of
    /// `conversation.workingFolder`, not one it was prepared or proposed in. Only its owner
    /// ends a folder with an end action.
    pub fn owns_working_folder(&self) -> bool {
        self.own_working_folder && self.working_folder.is_some()
    }

    /// Leaves its working folder for the workspace's; a folder it shared with the
    /// conversation that prepared it is no longer shared.
    pub fn leave_working_folder(&mut self) {
        self.working_folder = None;
        if let Some(by) = &mut self.prepared_by {
            by.shared_folder = false;
        }
    }
}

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
}

/// Converts US dollars to millionths of a dollar, rounding; negative amounts become 0.
pub fn usd_to_micros(usd: f64) -> u64 {
    if usd.is_finite() && usd > 0.0 {
        // Saturating float-to-int cast: amounts above u64::MAX micros are not meaningful anyway.
        (usd * 1_000_000.0).round() as u64
    } else {
        0
    }
}

/// Converts millionths of a US dollar to dollars.
pub fn micros_to_usd(micros: u64) -> f64 {
    micros as f64 / 1_000_000.0
}
