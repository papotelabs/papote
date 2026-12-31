//! Runs whose agent stopped without `end_run`. A run is begun in its agent's turn and ended in it;
//! a turn that ends first (a crash, a stop, a budget pause the person dismissed, a batch that
//! skipped some of its runs, a conversation closed or deleted) would leave it `running` for ever.
//! So each reading of the runs ([`Qa::runs_now`]) asks the core for the workspace's conversations
//! (`conversation.list`, behind `capability:conversations.read`) and stops each running run whose
//! conversation is listed with no turn in progress, or with a turn started after its agent last
//! acted on the run (`agentAt`): the turn that played it is over. A conversation that waits on the
//! person mid-turn (a question, a go-ahead, a budget pause) still has its turn: its runs go on.
//!
//! The conversation watched is the one that called `begin_run` (`begunIn`, from the call's
//! `_meta`: a child of a split batch plays its own runs), else the one the tab attached. A
//! conversation the list does not hold proves nothing (deleted, an automation's hidden run, older
//! than the rows answered), nor does a refusal (no grant): then, as for a run with no
//! conversation, a run whose agent has not acted on it for [`RUNNING_HOURS`] is stopped instead.
//!
//! A `pending` run with an attached conversation is checked too: the core stores that
//! conversation's first turn before the tab attaches it, so one listed with no turn in progress
//! ended its turn before `begin_run`, and the run is `failed` with [`NEVER_BEGUN`] (not
//! [`AUTO_STOPPED`]: it is not resumable). A run of a batch (a `batch` key) waits for its parent,
//! which may idle between its children's reports: only a conversation whose state is `ended`
//! fails it. A conversation still in a turn, one not listed, or no answer leaves it to the
//! one-hour rule of `Qa::fresh`.
//!
//! A run stopped here is marked [`AUTO_STOPPED`] (with [`AUTO_STOPPED_AT`]): should its agent come
//! back to it (`add_finding`, `mark_fixed`, `end_run`), it is running again
//! ([`Qa::run_for_agent`]); pruning keeps it for [`KEEP_STOPPED_DAYS`] ([`resumable`]).

use crate::model::str_of;
use crate::plugin::Qa;
use papote_plugin_sdk::Outbox;
use serde_json::{Value, json};
use std::collections::HashMap;

/// The core's request.
pub const LIST: &str = "conversation.list";
/// The most rows the core answers in one request.
const MOST: u32 = 200;
/// How long a run whose conversation cannot be checked may go with no act of its agent.
pub const RUNNING_HOURS: u64 = 24;
/// How long pruning keeps a run this module stopped, for its agent to come back to it.
pub const KEEP_STOPPED_DAYS: u64 = 7;
/// The key marking a run this module stopped.
pub const AUTO_STOPPED: &str = "autoStopped";
/// When this module stopped it.
pub const AUTO_STOPPED_AT: &str = "autoStoppedAt";
/// When its agent last acted on it (`begin_run`, `add_finding`, `mark_fixed`).
pub const AGENT_AT: &str = "agentAt";
/// The note of a run whose agent's turn ended before `end_run`.
pub const TURN_ENDED: &str = "The agent's turn ended without end_run: its conversation has no turn in progress, or a later one.";
/// The note of a pending run whose conversation's turn ended before its agent began it.
pub const NEVER_BEGUN: &str = "The conversation's turn ended (failed, stopped, or the conversation was ended or closed) before its agent began the run with begin_run.";

/// The core's `conversation.*` requests.
pub trait Conversations {
    fn request(&self, method: &str, params: &Value) -> Result<Value, String>;
}

/// No core (a native test that gives none): every request is refused.
pub struct NoConversations;

impl Conversations for NoConversations {
    fn request(&self, method: &str, _params: &Value) -> Result<Value, String> {
        Err(format!("{method}: no core answers here"))
    }
}

/// The params of the request: every state, as many rows as one answer holds (last active first).
pub fn list_params() -> Value {
    json!({ "limit": MOST })
}

/// What the core's answer says of one conversation it lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    /// No turn in progress; `ended` when the conversation's state is `ended`.
    Idle { ended: bool },
    /// A turn in progress (working, or waiting on the person), started then when known.
    Turn(Option<u64>),
}

/// The conversations of the core's `answer`, by id; `None` when it is not an answer.
pub fn seen(answer: &Value) -> Option<HashMap<String, Seen>> {
    let rows = answer["conversations"].as_array()?;
    let seen = rows
        .iter()
        .filter_map(|r| {
            let id = r["id"].as_str()?.to_owned();
            let live = r["state"] == "working" || r["turn"].is_object();
            let what = if live {
                Seen::Turn(r["turn"]["startedAt"].as_u64())
            } else {
                Seen::Idle {
                    ended: r["state"] == "ended",
                }
            };
            Some((id, what))
        })
        .collect();
    Some(seen)
}

/// The key, in a tool call's `_meta`, of the conversation that calls, `{ id, title }`.
pub const CALLER_META: &str = "papote/conversation";

/// The calling conversation the host names (`_meta[CALLER_META]`), as a run keeps it,
/// `{ id, title }`; `None` when there is none or it is not shaped so. Only the host sets it; it is
/// used to watch the run's turn and to link it, nothing more.
pub fn caller_ref(meta: &Value) -> Option<Value> {
    let id = meta.get("id")?.as_str()?.trim();
    let title = meta
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .trim();
    let fits = !id.is_empty() && id.chars().count() <= 200 && title.chars().count() <= 300;
    fits.then(|| json!({ "id": id, "title": title }))
}

/// The conversation that plays `run`: the one that began it, else the one the tab attached.
pub fn watched(run: &Value) -> Option<&str> {
    [&run["begunIn"], &run["conversation"]]
        .into_iter()
        .map(|c| str_of(c, "id"))
        .find(|id| !id.is_empty())
}

/// When `run`'s agent last acted on it: `agentAt`, else its start.
fn agent_at(run: &Value) -> u64 {
    run[AGENT_AT]
        .as_u64()
        .or_else(|| run["startedAt"].as_u64())
        .unwrap_or_default()
}

/// Why the running `run` is over, at `now`, given the conversations the core listed (`None`: no
/// answer); `None` while it may go on.
fn over(run: &Value, seen: Option<&HashMap<String, Seen>>, now: u64) -> Option<String> {
    let acted = agent_at(run);
    match watched(run).and_then(|id| seen?.get(id)) {
        Some(Seen::Idle { .. }) => Some(TURN_ENDED.to_owned()),
        Some(Seen::Turn(Some(started))) if *started > acted => Some(TURN_ENDED.to_owned()),
        Some(Seen::Turn(_)) => None,
        None => (now.saturating_sub(acted) > RUNNING_HOURS * 3_600_000).then(|| {
            format!("Its agent did not act on it for {RUNNING_HOURS} hours, and its conversation could not be checked.")
        }),
    }
}

/// Whether the pending `run`, which the tab attached a conversation to, is over: the core stores
/// the conversation's first turn before the tab attaches it, so one listed with no turn in
/// progress ended its turn before `begin_run`. A batch's pending run waits for its parent, which
/// may idle between its children's reports: only an `ended` conversation fails it.
fn pending_over(run: &Value, seen: Option<&HashMap<String, Seen>>) -> bool {
    match watched(run).and_then(|id| seen?.get(id)) {
        Some(Seen::Idle { ended }) => *ended || run["batch"].is_null(),
        _ => false,
    }
}

/// Whether pruning keeps `run`, at `now`, for its agent to come back to: one this module stopped
/// less than [`KEEP_STOPPED_DAYS`] ago.
pub fn resumable(run: &Value, now: u64) -> bool {
    let at = run[AUTO_STOPPED_AT].as_u64().unwrap_or_default();
    run[AUTO_STOPPED] == true && now.saturating_sub(at) < KEEP_STOPPED_DAYS * 86_400_000
}

impl Qa {
    /// Stops each running run of `runs` whose agent's turn is over; a stop the store refused is
    /// not one (the run stays running, and is checked again at the next reading).
    pub(crate) fn settle(&self, runs: &mut [Value]) {
        let checked = |r: &Value| match str_of(r, "state") {
            "running" => true,
            "pending" => watched(r).is_some(),
            _ => false,
        };
        if !runs.iter().any(checked) {
            return;
        }
        // A refusal (no grant) is logged by the core; the age limit stands in for it.
        let answer = self.conversations.request(LIST, &list_params()).ok();
        let seen = answer.as_ref().and_then(seen);
        let now = (self.sources.now)();
        for run in runs.iter_mut() {
            if str_of(run, "state") == "pending" {
                if pending_over(run, seen.as_ref()) {
                    let mut failed = run.clone();
                    failed["state"] = json!("failed");
                    failed["endedAt"] = json!(now);
                    failed["note"] = json!(NEVER_BEGUN);
                    match self.store.save_run(&failed) {
                        Ok(()) => *run = failed,
                        Err(e) => eprintln!("{e}"),
                    }
                }
                continue;
            }
            if str_of(run, "state") != "running" {
                continue;
            }
            let Some(note) = over(run, seen.as_ref(), now) else {
                continue;
            };
            let mut stopped = run.clone();
            stopped["state"] = json!("stopped");
            stopped["note"] = json!(note);
            stopped[AUTO_STOPPED] = json!(true);
            stopped[AUTO_STOPPED_AT] = json!(now);
            match self.store.save_run(&stopped) {
                Ok(()) => *run = stopped,
                Err(e) => eprintln!("{e}"),
            }
        }
    }

    /// Run `run_id`, which its agent acts on now: noted in `agentAt` while it is running, and one
    /// [`Qa::settle`] stopped is running again (the views hear it), as its agent is plainly at work
    /// on it. Any other run is answered as it is.
    pub(crate) fn run_for_agent(&self, run_id: &str, out: &mut Outbox) -> Result<Value, String> {
        let mut run = self.store.run(run_id)?;
        let reopened = str_of(&run, "state") == "stopped" && run[AUTO_STOPPED] == true;
        if reopened {
            run["state"] = json!("running");
            if let Some(fields) = run.as_object_mut() {
                for key in [AUTO_STOPPED, AUTO_STOPPED_AT, "note", "endedAt"] {
                    fields.remove(key);
                }
            }
        }
        if str_of(&run, "state") == "running" {
            run[AGENT_AT] = json!((self.sources.now)());
            self.store.save_run(&run)?;
        }
        if reopened {
            Self::changed(out);
        }
        Ok(run)
    }
}
