//! `papote.call_agent`: an agent hands a task to another agent of its workspace, found with
//! `papote.list_agents`. Three modes, the caller's choice:
//!
//! - **`nested`**: the called agent runs inside this conversation, in a turn of its own (a
//!   nested run, [`crate::conversation::TurnParent`]) that sees only the task; its last message
//!   is the call's result. The caller waits.
//! - **`handoff`**: the called agent becomes the conversation's agent and goes on with the task,
//!   in the same turn, seeing everything so far.
//! - **`new`**: a new conversation with the called agent, the task waiting in it unsent for
//!   the person to read and send. Nothing runs. With `workingFolder: "caller"` it works in the
//!   caller's working folder, which it shares and never owns ([`WorkingFolderOf`]). Sent by the
//!   person, it has its own agent's tools; its first message sent by an agent, it stays within
//!   the caller's ([`crate::tool_bound::lift_on_send`]).
//! - **`start`**: like `new`, but the task is sent at once and the conversation's turn runs in
//!   the background; the call returns with its id. Its turns draw on the caller's budget pool
//!   ([`crate::conversation::Turn::pool`]) and the caller controls it
//!   ([`crate::start_tools`]). It stays within the caller's tools for good.
//!
//! `nested` and `handoff` are judged by the approval level (`agent.call:<way>:<agent>`): a card
//! where it asks (Ask every and Ask for shells), no card where it allows (Only most important
//! and Never ask). `start` is judged as `conversation.child:start`, the first of the acts on a
//! conversation the caller started (`send`, `stop`, `close` and `wait` are the others): only Ask
//! every asks as shipped. `new` runs nothing, so it asks nothing.
//!
//! The called agent may get its own model and effort, never its own approval level: a nested
//! run and a handoff keep the caller's, and `new` gives it to the conversation it prepares.

use crate::confirm::{ConfirmSource, ConfirmWhy, ConfirmationData};
use crate::ids::{ConversationId, RunId, WorkspaceSlug};
use crate::notify::{BODY_MAX, NotificationData, NotifyAction, TITLE_MAX};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use ts_rs::TS;

/// Dotted name of the tool.
pub const CALL_AGENT: &str = "papote.call_agent";

/// Description of `papote.call_agent`.
pub const CALL_AGENT_DESCRIPTION: &str = "Hands a task to another agent of this workspace. \
Before a task, call papote__list_agents and use the agent whose description fits it better than \
you. mode `nested`: it runs inside this conversation as a sub-task, seeing only `task` (write it \
whole) and at most your tools; you wait, and its last message is this call's result, after \
`Outcome: completed` or `Outcome: stopped`. mode `handoff`: it takes this conversation over in the \
same turn, sees everything so far and goes on with `task`; you stop once this call returns. mode \
`new`: a new conversation with it, holding `task` unsent for the person to read and send; nothing \
runs. Once the person sends it, it has its own agent's tools, not bounded by yours; sent by an \
agent, or with mode `start`, it has at most yours. mode `start`: a new conversation with it that runs at once, in the background, on `task`; \
this call returns its id (c_...) and link, and you go on. Its cost and steps count against this \
turn's cap, as a nested run's do: this turn and every turn of the conversations it started share \
one budget, and when it is spent the turns drawing on it pause. You control a conversation you \
started, and only those, usually without the person being asked (their approval level may ask \
first: `conversation.child:` start, send, stop, close, wait). You are told when one changes state: a message from Papote in \
this conversation names it, gives its new state (its turn ended or was stopped, it needs the \
person's answer, or it was closed or deleted) and its last message cut short, and starts a turn \
of yours when you are idle, unless someone else closed or deleted it (then it waits for your next \
turn); your own stop or close is not told. So do not poll, and wait only when you cannot go on without it. \
papote__wait_conversation waits for its turn to end or to need the person's answer and gives its \
last message, papote__send_message sends \
it a request (its turn draws on the same budget), papote__read_conversation and \
papote__list_conversations (`startedBy`) show it, papote__stop_conversation stops its turn and \
papote__close_conversation closes it. With mode `new` or `start`, `workingFolder: \"caller\"` makes \
that conversation work in this conversation's working folder, on the same files, instead of a \
folder of its own (in the workspace folder when this conversation has none of its own); it shares \
the folder and cannot end it. The person may be asked first, as the conversation's approval level \
says (for `start`, as `conversation.child:start`, no card where it allows it). In every mode the called agent keeps your approval \
level. A called agent cannot hand off; calls nest at most 3 deep, and so do started conversations \
(a started conversation's agent may start one too).";

/// Most characters of `task`.
pub const TASK_MAX: usize = 20_000;

/// How deep nested runs go: a run three calls down cannot call a fourth.
pub const MAX_DEPTH: usize = 3;

/// The `inputSchema`.
pub fn call_agent_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "agent": {
                "type": "string",
                "description": "The agent's name, as papote__list_agents gives it (`mockups.designer`)."
            },
            "task": {
                "type": "string",
                "minLength": 1,
                "maxLength": TASK_MAX,
                "description": "The whole task. A nested agent sees nothing else."
            },
            "mode": {
                "type": "string",
                "enum": ["nested", "handoff", "new", "start"]
            },
            "workingFolder": {
                "type": "string",
                "enum": ["caller"],
                "description": "Only with mode `new` or `start`. `caller`: the new conversation works in your conversation's working folder instead of one of its own."
            }
        },
        "required": ["agent", "task", "mode"],
        "additionalProperties": false
    })
}

/// How the called agent runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Inside the caller's call, in this conversation.
    Nested,
    /// In the caller's place, in this conversation.
    Handoff,
    /// In a new conversation, unsent.
    New,
    /// In a new conversation, sent at once and run in the background, on the caller's budget
    /// pool.
    Start,
}

/// A checked call.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallPlan {
    /// The called agent's name.
    pub agent: String,
    /// The task, trimmed.
    pub task: String,
    /// How it runs.
    pub mode: Mode,
    /// `workingFolder`, with [`Mode::New`] or [`Mode::Start`] only: whose working folder the prepared conversation
    /// works in. `None`: as any new conversation (a folder of its own when the workspace's
    /// setting says so, else the workspace folder).
    #[serde(default, rename = "workingFolder")]
    pub working_folder: Option<WorkingFolderOf>,
}

/// Whose working folder a conversation prepared by `new` works in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkingFolderOf {
    /// The calling conversation's: the prepared one gets a copy of its saved folder and never
    /// owns it (it makes none, and cannot end it). The workspace folder when the caller has
    /// none of its own.
    Caller,
}

/// Checks a call's input: an agent named, a task of 1 to [`TASK_MAX`] characters once
/// trimmed, a mode, and `workingFolder` only with mode `new`.
pub fn parse_call(input: &Value) -> Result<CallPlan, String> {
    let mut plan: CallPlan =
        serde_json::from_value(input.clone()).map_err(|e| format!("invalid params: {e}"))?;
    plan.agent = plan.agent.trim().to_owned();
    plan.task = plan.task.trim().to_owned();
    if plan.working_folder.is_some() && !matches!(plan.mode, Mode::New | Mode::Start) {
        return Err(
            "invalid params: `workingFolder` goes with mode `new` or `start` only: a nested run \
             and a handoff already work in this conversation's folder"
                .into(),
        );
    }
    if plan.agent.is_empty() {
        return Err("invalid params: name the agent".into());
    }
    if plan.task.is_empty() {
        return Err("invalid params: the task is empty".into());
    }
    if plan.task.chars().count() > TASK_MAX {
        return Err(format!(
            "invalid params: the task is over {TASK_MAX} characters"
        ));
    }
    Ok(plan)
}

/// The gate card's data, before a `nested`, `handoff` or `start` call runs. The person reads
/// it: `label` is the called agent's display label, which may hold a plugin's display name;
/// the details give its name once too, so the person can tell exactly which agent it is.
pub fn confirmation(plan: &CallPlan, label: &str) -> ConfirmationData {
    let label = label_line(label, &plan.agent);
    let action = match plan.mode {
        Mode::Handoff => format!("Hand this conversation over to {label}"),
        Mode::Start => format!("Start a conversation with {label}"),
        _ => format!("Run {label} on a task"),
    };
    let named = format!(
        "**{}** ({})",
        crate::card_text::markdown_text(&label),
        crate::card_text::code_span(&clip_line(&plan.agent, LABEL_MAX))
    );
    let details = format!(
        "{}\n\n{}",
        what_happens(plan.mode, &named),
        quoted(&plan.task)
    );
    let action = crate::card_text::cut(&action, crate::confirm::ACTION_MAX);
    ConfirmationData {
        tool: Some(CALL_AGENT.into()),
        ..ConfirmationData::of(
            ConfirmSource::Gate,
            action,
            details,
            ConfirmWhy::ChangesWorkspace,
        )
    }
}

/// What the call does, `named` being the agent as the details write it (Markdown).
fn what_happens(mode: Mode, named: &str) -> String {
    match mode {
        Mode::Handoff => format!(
            "{named} becomes this conversation's agent and goes on with this task, seeing \
             everything so far:"
        ),
        Mode::Start => format!(
            "A new conversation with {named} starts at once and runs in the background, on \
             this conversation's approval level, its cost counted against this turn's cap. It \
             gets this task:"
        ),
        _ => format!(
            "{named} runs inside this conversation with at most the tools of the agent that \
             calls it, sees only this task, and answers it:"
        ),
    }
}

/// Most characters of an agent's label or name on a card.
const LABEL_MAX: usize = 80;

/// `label` as a card writes it: one line, its hidden characters shown as escapes, at most
/// [`LABEL_MAX`] characters; `name` when nothing is left.
fn label_line(label: &str, name: &str) -> String {
    let line = clip_line(&crate::card_text::visible(label), LABEL_MAX);
    if line.is_empty() {
        clip_line(name, LABEL_MAX)
    } else {
        line
    }
}

/// The task as a Markdown quote.
fn quoted(task: &str) -> String {
    task.lines()
        .map(|l| format!("> {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The result of a nested run that finished: its outcome, then its last message.
pub fn completed_text(agent: &str, last: Option<&str>) -> String {
    match last.map(str::trim).filter(|t| !t.is_empty()) {
        Some(text) => format!("Outcome: completed\n\n{text}"),
        None => format!("Outcome: completed\n\n({agent} ended without a message.)"),
    }
}

/// The result of a nested run the person stopped.
pub fn stopped_text(agent: &str) -> String {
    format!("Outcome: stopped\n\nThe person stopped {agent}'s run before it answered.")
}

/// The result of a handoff: what the new agent reads first.
pub fn handoff_text(from: &str, to: &str, task: &str) -> String {
    format!(
        "Handed over. You are now {to}, this conversation's agent: {from} handed it to you, \
         with this task:\n\n{task}"
    )
}

/// The in-app link to conversation `id` of workspace `slug` that the result of `new` and its
/// card's button carry. The one place it is written: a rejection finds the card by it.
pub fn prepared_link(slug: &WorkspaceSlug, id: &ConversationId) -> String {
    format!("/w/{slug}?c={id}")
}

/// The result of `new`: where the prepared conversation is.
pub fn prepared_text(agent: &str, title: &str, link: &str) -> String {
    format!(
        "Prepared a conversation with {agent}, not sent: [{title}]({link}). The task waits \
         there for the person to read and send."
    )
}

/// The result of `start`: where the running conversation is.
pub fn started_text(agent: &str, title: &str, id: &ConversationId, link: &str) -> String {
    format!(
        "Started a conversation with {agent} on your task, running in the background: \
         [{title}]({link}) (id {id}). Its cost counts against this turn's cap. You will be told when its state changes, so do \
         not poll it; wait for it with papote__wait_conversation only when you must, send it a request with papote__send_message, stop it with \
         papote__stop_conversation or close it with papote__close_conversation."
    )
}

/// What the result of `new` adds for `workingFolder: "caller"`: `folder` is the caller's own
/// working folder (its path in the workspace folder) the prepared conversation shares, `None`
/// when the caller has none of its own.
pub fn shared_folder_text(folder: Option<&str>) -> String {
    match folder {
        Some(path) => format!(
            " It works in this conversation's working folder, `{path}`, on the same files: \
             it shares the folder and cannot end it."
        ),
        None => " This conversation has no working folder of its own, so the new one works \
                 in the workspace folder."
            .to_owned(),
    }
}

/// `agent-call` data: the call a nested run answers, written once when the run starts.
///
/// The run's live state, duration and cost are not here: the card's view reads them from the
/// conversation's `turns` at `run` (the nested [`crate::conversation::Turn`]). The card has no
/// `status` (it waits for nobody, and no review step is built); its `outcome` is set when the
/// run ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AgentCallData {
    /// The called agent's name.
    pub agent: String,
    /// The whole task, as the nested agent read it.
    pub task: String,
    /// The nested run: its turn, which `turns` of the conversation holds.
    pub run: RunId,
}

/// How a nested run ended, as the card records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AgentCallEnd {
    /// The called agent answered; its last message is the call's result.
    Completed,
    /// The person stopped it (its own Stop on a card inside it, or the whole turn's).
    Stopped,
    /// Papote restarted while it ran; its caller gets the cut-off result on **Resume**.
    Interrupted,
}

/// `agent-call` outcome, saved when the nested run ends.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct AgentCallOutcome {
    /// How it ended.
    pub outcome: AgentCallEnd,
}

/// `agent-call` data for a nested run `run` of `plan`.
pub fn agent_call_data(plan: &CallPlan, run: RunId) -> AgentCallData {
    AgentCallData {
        agent: plan.agent.clone(),
        task: plan.task.clone(),
        run,
    }
}

/// The card's plain text: `Called <label>: <task, first line>`. The person reads it (Copy
/// text, an export), so it names the agent by its display `label`.
pub fn agent_call_fallback(data: &AgentCallData, label: &str) -> String {
    let first = data
        .task
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    format!(
        "Called {}: {}",
        label_line(label, &data.agent),
        clip_line(first, FALLBACK_TASK_MAX)
    )
}

/// Most characters of the task in the card's `fallback`.
const FALLBACK_TASK_MAX: usize = 200;

/// The `notification` card the original conversation shows for a prepared one: a button that
/// opens it. Title and body are one line each, clipped to the notification limits. The person
/// reads it: `label` is the called agent's display label, never its name.
pub fn prepared_notification(label: &str, title: &str, link: &str) -> NotificationData {
    NotificationData {
        title: clip_line(&format!("Conversation prepared with {label}"), TITLE_MAX),
        body: Some(clip_line(title, BODY_MAX)),
        action: Some(NotifyAction::Link {
            label: "Open conversation".into(),
            link: link.into(),
        }),
        mcp_link: None,
    }
}

/// `text` on one line, at most `max` characters (an ellipsis ends a clipped one).
fn clip_line(text: &str, max: usize) -> String {
    let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
    crate::card_text::cut(&line, max)
}

#[cfg(test)]
#[path = "call_agent_tests.rs"]
mod tests;
