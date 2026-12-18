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
//!   caller's working folder, which it shares and never owns ([`WorkingFolderOf`]).
//!
//! `nested` and `handoff` are held on the gate's card as the conversation's approval level says
//! (`agent.call:*`: Ask every and Ask for shells ask, Only most important and Never ask do not);
//! `new` runs nothing, so it asks nothing.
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
runs. With mode `new` only, `workingFolder: \"caller\"` makes that conversation work in this \
conversation's working folder, on the same files, instead of a folder of its own (in the \
workspace folder when this conversation has none of its own); it shares the folder and cannot \
end it. The person may be asked first, as the conversation's approval mode says. In every mode \
the called agent keeps your approval level. A called agent cannot hand off; calls nest at most \
3 deep.";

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
                "enum": ["nested", "handoff", "new"]
            },
            "workingFolder": {
                "type": "string",
                "enum": ["caller"],
                "description": "Only with mode `new`. `caller`: the new conversation works in your conversation's working folder instead of one of its own."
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
    /// `workingFolder`, with [`Mode::New`] only: whose working folder the prepared conversation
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
    if plan.working_folder.is_some() && plan.mode != Mode::New {
        return Err(
            "invalid params: `workingFolder` goes with mode `new` only: a nested run and a \
             handoff already work in this conversation's folder"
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

/// The gate card's data, before a `nested` or `handoff` call runs.
pub fn confirmation(plan: &CallPlan) -> ConfirmationData {
    let action = match plan.mode {
        Mode::Handoff => format!("Hand this conversation over to {}", plan.agent),
        _ => format!("Run {} on a task", plan.agent),
    };
    let details = format!("{}\n\n{}", what_happens(plan), quoted(&plan.task));
    ConfirmationData {
        source: ConfirmSource::Gate,
        action: crate::card_text::cut(&action, crate::confirm::ACTION_MAX),
        details,
        why: ConfirmWhy::ChangesWorkspace,
        tool: Some(CALL_AGENT.into()),
        host: None,
        first_use: false,
        plugin: None,
        target: None,
        warnings: Vec::new(),
        type_to_confirm: None,
        choices: Vec::new(),
        plans: None,
        account_card: false,
    }
}

fn what_happens(plan: &CallPlan) -> String {
    match plan.mode {
        Mode::Handoff => format!(
            "**{}** becomes this conversation's agent and goes on with this task, seeing \
             everything so far:",
            plan.agent
        ),
        _ => format!(
            "**{}** runs inside this conversation with at most the tools of the agent that \
             calls it, sees only this task, and answers it:",
            plan.agent
        ),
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

/// The card's plain text: `Called <agent>: <task, first line>`.
pub fn agent_call_fallback(data: &AgentCallData) -> String {
    let first = data
        .task
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or("");
    format!(
        "Called {}: {}",
        data.agent,
        clip_line(first, FALLBACK_TASK_MAX)
    )
}

/// Most characters of the task in the card's `fallback`.
const FALLBACK_TASK_MAX: usize = 200;

/// The `notification` card the original conversation shows for a prepared one: a button that
/// opens it. Title and body are one line each, clipped to the notification limits.
pub fn prepared_notification(agent: &str, title: &str, link: &str) -> NotificationData {
    NotificationData {
        title: clip_line(&format!("Conversation prepared with {agent}"), TITLE_MAX),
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
mod tests {
    use super::*;

    #[test]
    fn the_prepared_notification_opens_the_conversation_on_one_clipped_line() {
        let data = prepared_notification("reviewer", "Review\nmain.rs", "/w/dev?c=c1");
        assert_eq!(data.title, "Conversation prepared with reviewer");
        assert_eq!(data.body.as_deref(), Some("Review main.rs"));
        assert_eq!(
            data.action,
            Some(NotifyAction::Link {
                label: "Open conversation".into(),
                link: "/w/dev?c=c1".into()
            })
        );
        let long = prepared_notification(&"a".repeat(500), &"b".repeat(BODY_MAX + 5), "/w/d?c=1");
        assert_eq!(long.title.chars().count(), TITLE_MAX);
        assert_eq!(long.body.unwrap().chars().count(), BODY_MAX);
    }

    #[test]
    fn parse_needs_agent_task_and_mode() {
        let p =
            parse_call(&json!({ "agent": " reviewer ", "task": " Review it. ", "mode": "nested" }))
                .unwrap();
        assert_eq!(p.agent, "reviewer");
        assert_eq!(p.task, "Review it.");
        assert_eq!(p.mode, Mode::Nested);
        assert!(
            parse_call(&json!({ "agent": "r", "task": "t" })).is_err(),
            "no mode"
        );
        assert!(parse_call(&json!({ "agent": "r", "task": "  ", "mode": "new" })).is_err());
        assert!(parse_call(&json!({ "agent": "", "task": "t", "mode": "new" })).is_err());
        assert!(parse_call(&json!({ "agent": "r", "task": "t", "mode": "later" })).is_err());
        assert!(
            parse_call(&json!({ "agent": "r", "task": "t", "mode": "new", "review": true }))
                .is_err()
        );
        let long = "x".repeat(TASK_MAX + 1);
        assert!(parse_call(&json!({ "agent": "r", "task": long, "mode": "new" })).is_err());
    }

    #[test]
    fn the_callers_working_folder_is_asked_for_only_with_mode_new() {
        let call = |mode: &str, folder: Value| {
            parse_call(&json!({ "agent": "r", "task": "t", "mode": mode, "workingFolder": folder }))
        };
        let plan = call("new", json!("caller")).unwrap();
        assert_eq!(plan.working_folder, Some(WorkingFolderOf::Caller));
        let plain = parse_call(&json!({ "agent": "r", "task": "t", "mode": "new" })).unwrap();
        assert_eq!(
            plain.working_folder, None,
            "not asked: as any new conversation"
        );
        for mode in ["nested", "handoff"] {
            let refused = call(mode, json!("caller")).unwrap_err();
            assert!(
                refused.contains("`workingFolder` goes with mode `new` only"),
                "{mode}: {refused}"
            );
        }
        // Nothing but `caller`: no path, no flag.
        for bad in [
            json!("own"),
            json!(".papote/work/a"),
            json!(true),
            json!(""),
        ] {
            assert!(call("new", bad.clone()).is_err(), "{bad}");
        }
        // The schema offers what the parser takes.
        let schema = call_agent_schema();
        assert_eq!(
            schema["properties"]["workingFolder"]["enum"],
            json!(["caller"])
        );
        assert!(CALL_AGENT_DESCRIPTION.contains("`workingFolder: \"caller\"`"));
    }

    #[test]
    fn the_result_says_where_a_conversation_sharing_the_callers_folder_works() {
        let shared = shared_folder_text(Some(".papote/work/a"));
        assert!(shared.contains("`.papote/work/a`") && shared.contains("cannot end it"));
        assert!(shared_folder_text(None).contains("works in the workspace folder"));
    }

    #[test]
    fn the_card_says_what_runs_and_quotes_the_task() {
        let plan = CallPlan {
            agent: "mockups.designer".into(),
            task: "Draw the Files tab.\nIn ui kind.".into(),
            mode: Mode::Handoff,
            working_folder: None,
        };
        let data = confirmation(&plan);
        assert_eq!(data.source, ConfirmSource::Gate);
        assert_eq!(data.tool.as_deref(), Some(CALL_AGENT));
        assert_eq!(
            data.action,
            "Hand this conversation over to mockups.designer"
        );
        assert!(
            data.details
                .contains("> Draw the Files tab.\n> In ui kind."),
            "{}",
            data.details
        );
    }

    #[test]
    fn the_agent_call_card_reads_as_a_line_and_round_trips() {
        let plan = CallPlan {
            agent: "reviewer".into(),
            task: "\nReview main.rs.\nLook at errors.".into(),
            mode: Mode::Nested,
            working_folder: None,
        };
        let run = RunId::parse("r_01ARZ3NDEKTSV4RRFFQ69G5FAV").unwrap();
        let data = agent_call_data(&plan, run);
        assert_eq!(
            agent_call_fallback(&data),
            "Called reviewer: Review main.rs."
        );
        let long = AgentCallData {
            task: "x".repeat(500),
            ..data.clone()
        };
        assert_eq!(
            agent_call_fallback(&long).chars().count(),
            "Called reviewer: ".len() + FALLBACK_TASK_MAX
        );
        let json = serde_json::to_value(&data).unwrap();
        assert_eq!(
            json,
            json!({ "agent": "reviewer", "task": plan.task, "run": "r_01ARZ3NDEKTSV4RRFFQ69G5FAV" })
        );
        assert_eq!(serde_json::from_value::<AgentCallData>(json).unwrap(), data);
        let outcome = serde_json::to_value(AgentCallOutcome {
            outcome: AgentCallEnd::Interrupted,
        })
        .unwrap();
        assert_eq!(outcome, json!({ "outcome": "interrupted" }));
    }

    #[test]
    fn results_lead_with_the_outcome() {
        assert_eq!(
            completed_text("r", Some(" Done. ")),
            "Outcome: completed\n\nDone."
        );
        assert!(completed_text("r", None).contains("ended without a message"));
        assert!(stopped_text("r").starts_with("Outcome: stopped"));
    }
}
