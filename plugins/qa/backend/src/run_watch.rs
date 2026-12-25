//! Runs whose agent stopped without `end_run`. A run is begun in its agent's turn and ended in it;
//! a turn that ends first (a crash, a stop, a budget pause the person dismissed, a batch that
//! skipped some of its runs, a conversation closed or deleted) would leave it `running` for ever.
//! So each reading of the runs ([`Qa::runs_now`]) asks the core which conversations still have a
//! turn in progress (`conversation.list`, behind `capability:conversations.read`) and stops each
//! running run whose conversation is not one of them, saying why in its `note`. A conversation
//! that waits on the person mid-turn (a question, a go-ahead, a budget pause) still has its turn:
//! its runs go on.
//!
//! The conversation watched is the one that called `begin_run` (`begunIn`, from the call's
//! `_meta`: a child of a split batch plays its own runs), else the one the tab attached. When the
//! core cannot tell (no grant, more live conversations than one answer holds) or the run has no
//! conversation, a run running for more than [`RUNNING_HOURS`] is stopped instead. A run stopped
//! here is marked [`AUTO_STOPPED`]: should its agent come back to it (`add_finding`, `mark_fixed`,
//! `end_run`), it is running again ([`Qa::run_for_agent`]).

use crate::model::str_of;
use crate::plugin::Qa;
use serde_json::{Value, json};
use std::collections::HashSet;

/// The core's request.
pub const LIST: &str = "conversation.list";
/// The states a conversation with a turn in progress shows.
const LIVE_STATES: [&str; 2] = ["working", "needs-you"];
/// The most rows the core answers in one request.
const MOST: u32 = 200;
/// How long a run whose conversation cannot be checked may stay `running`.
pub const RUNNING_HOURS: u64 = 24;
/// The key marking a run this module stopped.
pub const AUTO_STOPPED: &str = "autoStopped";
/// The note of a run whose agent's turn ended before `end_run`.
pub const TURN_ENDED: &str = "The agent's turn ended without end_run: its conversation no longer has a turn in progress (idle, done, ended or deleted).";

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

/// The params of the request for the conversations that may have a turn in progress.
pub fn live_params() -> Value {
    json!({ "states": LIVE_STATES, "limit": MOST })
}

/// The ids of the conversations with a turn in progress in the core's `answer`: those working,
/// and those that need the person while a turn waits on them. `None` when the answer does not
/// hold them all, or is not one.
pub fn live_ids(answer: &Value) -> Option<HashSet<String>> {
    let rows = answer["conversations"].as_array()?;
    if answer["total"].as_u64()? > rows.len() as u64 {
        return None;
    }
    let live = rows
        .iter()
        .filter(|r| r["state"] == "working" || r["turn"].is_object())
        .filter_map(|r| r["id"].as_str().map(str::to_owned))
        .collect();
    Some(live)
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

/// Why the running `run` is over, at `now`, given the conversations with a turn in progress
/// (`None`: not known); `None` while it may go on.
fn over(run: &Value, live: Option<&HashSet<String>>, now: u64) -> Option<String> {
    match (watched(run), live) {
        (Some(id), Some(live)) => (!live.contains(id)).then(|| TURN_ENDED.to_owned()),
        _ => {
            let started = run["startedAt"].as_u64().unwrap_or_default();
            (now.saturating_sub(started) > RUNNING_HOURS * 3_600_000).then(|| {
                format!("No end_run came within {RUNNING_HOURS} hours, and the agent's conversation could not be checked.")
            })
        }
    }
}

impl Qa {
    /// Stops (and saves) each running run of `runs` whose agent's turn is over.
    pub(crate) fn settle(&self, runs: &mut [Value]) {
        if !runs.iter().any(|r| str_of(r, "state") == "running") {
            return;
        }
        // A refusal (no grant) is logged by the core; the age limit stands in for it.
        let answer = self.conversations.request(LIST, &live_params()).ok();
        let live = answer.as_ref().and_then(live_ids);
        let now = (self.sources.now)();
        for run in runs.iter_mut() {
            if str_of(run, "state") != "running" {
                continue;
            }
            let Some(note) = over(run, live.as_ref(), now) else {
                continue;
            };
            run["state"] = json!("stopped");
            run["note"] = json!(note);
            run[AUTO_STOPPED] = json!(true);
            if let Err(e) = self.store.save_run(run) {
                eprintln!("{e}");
            }
        }
    }

    /// Run `run_id`, which its agent acts on: one [`Qa::settle`] stopped is running again, as its
    /// agent is plainly at work on it.
    pub(crate) fn run_for_agent(&self, run_id: &str) -> Result<Value, String> {
        let mut run = self.store.run(run_id)?;
        if str_of(&run, "state") == "stopped" && run[AUTO_STOPPED] == true {
            run["state"] = json!("running");
            if let Some(fields) = run.as_object_mut() {
                fields.remove(AUTO_STOPPED);
                fields.remove("note");
                fields.remove("endedAt");
            }
            self.store.save_run(&run)?;
        }
        Ok(run)
    }
}
