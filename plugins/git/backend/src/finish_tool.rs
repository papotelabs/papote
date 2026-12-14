//! The agent's `git.finish` (wiki: Git plugin › The agent's `git.finish` and its card): asks the
//! person, on the core's confirmation card with three choices, how the conversation's worktree
//! ends, waits for the answer, then does the end action itself, all in its one call: the runner
//! serves one message at a time, so the plugin cannot answer an `endPlan` while the tool waits.
//!
//! - **Where.** Only in a conversation whose working folder (`_meta["papote/workingFolder"]`) is
//!   `.papote/work/<slug>` and whose record names that conversation (`papote/conversation`):
//!   anywhere else it refuses `not-a-worktree`.
//! - **The card.** `confirm.ask` with the manifest's end actions as `choices` (push, merge,
//!   discard; the one `action` names first) and a **static** plan for each in `plans`, which the
//!   end dialog shows as it is: the merge plan holds every field any way of joining needs, each
//!   commit message titled with when it applies. Its `details` is Markdown from git: the branch,
//!   the commits ahead of the current branch, the uncommitted files.
//! - **The end.** [`finish::run`] with the choice and the dialog's options: the facts read again,
//!   the checks run again, a merge only into the target the plan named. A refusal is the tool's
//!   error, so the core does not end the conversation; a cancel or a stop is `cancelled`.
//!   Nothing the agent writes reaches git.
//! - **Time.** The core gives the call [`TOOL_MS`] and pauses it while the person decides: the
//!   preparing and the end share what is left of it, less [`RESERVE_MS`] for the reply.

use serde_json::{Map, Value, json};

use crate::finish::{self, Action, Call, Facts};
use crate::finish_plan;
use crate::git::{Git, WORKSPACE, deadline_in};
use crate::host::Host;
use crate::limits::{Limits, MergeHow};
use crate::paths::relative_to;
use crate::worktree;

/// The tool's bare name.
pub const NAME: &str = "finish";
/// Its arguments.
pub const KEYS: [&str; 1] = ["action"];
/// The choices of the card, in the menu's titles, in their default order.
const CHOICES: [(&str, &str, &str, bool); 3] = [
    ("push", "End and push to a branch", "upload", false),
    ("merge", "End and merge into the current branch", "git-merge", false),
    ("discard", "End and discard", "trash-2", true),
];
/// The most commits and files the card's details name.
const SHOWN: usize = 20;
const MESSAGE_TITLE: &str = "Commit message (squash or merge commit)";
const COMMIT_FIRST_TITLE: &str = "Commit message of the uncommitted files (rebase or merge commit)";
/// The time the core gives a tool call, paused while a card waits for the person.
const TOOL_MS: u64 = 120_000;
/// What the end leaves of [`TOOL_MS`] for the views' read after it (`plugin.rs`, 10 s) and the
/// reply.
const RESERVE_MS: u64 = 13_000;
/// The most the preparing (the facts, the three plans) may take, so the end keeps most of the time.
const PREPARE_MS: u64 = 30_000;

/// What the tool asks before the wait, and what it needs after.
struct Asked {
    params: Value,
    path: String,
    conversation: String,
}

/// The schema of `git.finish`.
pub fn schema() -> Value {
    json!({
        "name": NAME,
        "description": "Ends this conversation's Git worktree, as the person decides: call it when the work is done, committed or \
                        ready to be (the dialog commits what is left), and the person should choose what happens to it. Shows a \
                        card with End and push to a branch, End and merge into the current branch, and End and discard, and waits \
                        for the person's choice and its dialog. Answers { outcome: pushed | merged | discarded | cancelled, details }. \
                        After pushed, merged or discarded the worktree is gone and the conversation ends when this turn completes: \
                        stop working. Refused in a conversation that has no worktree of its own. Use it instead of closing the \
                        conversation when it has a worktree.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["push", "merge", "discard"], "description": "The choice to show first; it decides nothing." },
            },
            "additionalProperties": false,
        },
    })
}

/// Runs `git.finish`: `arguments` checked against [`KEYS`] already, `meta` the call's `_meta`.
/// Ok when an action was done or the person cancelled (`ended` true for the first); Err with the
/// text the agent reads otherwise.
pub fn call(host: &mut dyn Host, workspace: &str, limits: &Limits, arguments: &Value, meta: &Value) -> Result<(Value, bool), String> {
    let first = match arguments.get("action") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) if Action::parse(id).is_some() => Some(id.clone()),
        Some(_) => return Err("action must be push, merge or discard".to_owned()),
    };
    let started = std::time::Instant::now();
    let asked = {
        let mut git = Git::new(host, WORKSPACE, vec![workspace.to_owned()], limits.timeout_read_ms).until(Some(deadline_in(PREPARE_MS)));
        prepare(&mut git, workspace, limits, meta, first.as_deref())?
    };
    let prepared = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let answer = host.confirm(&asked.params.to_string()).map_err(|why| format!("could not ask the person: {why}"))?;
    let answer: Value = serde_json::from_str(&answer).map_err(|e| format!("confirm.ask: the core's answer is not JSON: {e}"))?;
    if answer["decision"] != json!("confirmed") {
        let reason = answer["reason"].as_str().unwrap_or("cancelled");
        let details = format!("The person did not end the worktree ({reason}): it is as it was. Go on as they say.");
        return Ok((json!({ "outcome": "cancelled", "details": details }), false));
    }
    let choice = answer["choice"].as_str().unwrap_or_default();
    let action = Action::parse(choice).ok_or_else(|| format!("confirm.ask answered the choice {choice:?}, which is no end action"))?;
    let options = match &answer["options"] {
        Value::Object(map) => map.clone(),
        _ => Map::new(),
    };
    let call = Call { conversation: asked.conversation, path: asked.path, action, options };
    let mut git = Git::new(host, WORKSPACE, vec![workspace.to_owned()], limits.timeout_read_ms).until(Some(deadline_in(end_budget(prepared))));
    let ended = finish::run(&mut git, workspace, limits, &call);
    if ended["ok"] != json!(true) {
        let reason = ended["reason"].as_str().unwrap_or("failed");
        let message = ended["message"].as_str().unwrap_or("git did not do it");
        return Err(format!("{reason}: {message}. The worktree was not ended and the conversation goes on."));
    }
    let outcome = match action {
        Action::Push => "pushed",
        Action::Merge => "merged",
        Action::Discard => "discarded",
    };
    let mut details = ended["message"].as_str().unwrap_or_default().to_owned();
    for warning in ended["warnings"].as_array().into_iter().flatten().filter_map(Value::as_str) {
        details.push_str(&format!(". Warning: {warning}"));
    }
    details.push_str(". The conversation ends when this turn completes: stop here.");
    Ok((json!({ "outcome": outcome, "details": details }), true))
}

/// The time the end has once the person answered, when preparing took `prepared` ms: the core's
/// timer goes on from where it stopped for the card, and [`RESERVE_MS`] is kept for the reply.
pub(crate) fn end_budget(prepared: u64) -> u64 {
    TOOL_MS.saturating_sub(RESERVE_MS).saturating_sub(prepared)
}

/// The worktree of the calling conversation, its plans and the card's params.
fn prepare(git: &mut Git, workspace: &str, limits: &Limits, meta: &Value, first: Option<&str>) -> Result<Asked, String> {
    let (path, conversation) = own_worktree(git, workspace, meta)?;
    let facts = finish::gather(git, workspace, &path, &conversation).map_err(|r| said(&r))?;
    let mut plans = Map::new();
    for (id, ..) in CHOICES {
        let action = Action::parse(id).ok_or("no such action")?;
        let call = Call { conversation: conversation.clone(), path: path.clone(), action, options: Map::new() };
        let plan = plan(git, limits, &facts, &call).unwrap_or_else(|r| finish_plan::refused(&r));
        plans.insert(id.to_owned(), plan);
    }
    let mut choices: Vec<Value> = CHOICES
        .iter()
        .map(|(id, title, icon, danger)| {
            let mut choice = json!({ "id": id, "title": title, "icon": icon });
            if *danger {
                choice["danger"] = json!(true);
            }
            choice
        })
        .collect();
    if let Some(index) = first.and_then(|id| choices.iter().position(|c| c["id"] == id)) {
        let picked = choices.remove(index);
        choices.insert(0, picked);
    }
    let params = json!({
        "action": "End this conversation and its worktree",
        "target": facts.branch,
        "details": details(git, &facts).map_err(|r| said(&r))?,
        "choices": choices,
        "plans": plans,
    });
    Ok(Asked { params, path, conversation })
}

/// A refusal's text for the agent.
fn said(refusal: &Value) -> String {
    format!("{}: {}", refusal["reason"].as_str().unwrap_or("failed"), refusal["message"].as_str().unwrap_or_default())
}

/// The calling conversation's worktree, `.papote/work/<slug>`, and its id; `not-a-worktree`
/// unless the working folder is one the record gives this conversation.
fn own_worktree(git: &Git, workspace: &str, meta: &Value) -> Result<(String, String), String> {
    let not_one = |why: &str| format!("not-a-worktree: {why}. git.finish ends a conversation's own Git worktree; there is nothing to finish here");
    let conversation = meta[crate::plugin::CONVERSATION]["id"].as_str().filter(|id| !id.is_empty());
    let conversation = conversation.ok_or_else(|| not_one("no conversation is calling"))?;
    let folder = meta[crate::plugin::WORKING_FOLDER].as_str().ok_or_else(|| not_one("this conversation works in the workspace folder"))?;
    let path = relative_to(folder, workspace).filter(|p| !p.is_empty()).ok_or_else(|| not_one("this conversation works in the workspace folder"))?;
    let slug = worktree::slug_of_path(&path).ok_or_else(|| not_one("this conversation's folder is no worktree Git made"))?;
    let record = worktree::read_record(git);
    if worktree::entry_of(&record, slug, conversation).is_none_or(worktree::is_removed) {
        return Err(not_one("this worktree is not this conversation's"));
    }
    Ok((path.clone(), conversation.to_owned()))
}

/// The end plan of `call`, static: the merge plan holds every field any way of joining needs,
/// its summary says what each does, and its target is the one the end will require.
fn plan(git: &mut Git, limits: &Limits, facts: &Facts, call: &Call) -> Result<Value, Value> {
    let inputs = finish::inputs(git, limits, facts, call)?;
    let blockers = finish::blockers(git, facts, call.action, &inputs)?;
    let mut plan = finish_plan::plan(git, facts, call, &inputs, &blockers, finish_plan::Summary::EveryWay)?;
    if call.action != Action::Merge {
        return Ok(plan);
    }
    // A rebase drafts no commit message: the squash's stands for it.
    let message = if inputs.how == MergeHow::Rebase {
        let squash = Call { conversation: call.conversation.clone(), path: call.path.clone(), action: Action::Merge, options: how(MergeHow::Squash) };
        finish::inputs(git, limits, facts, &squash)?.message
    } else {
        inputs.message
    };
    let mut options: Vec<Value> = plan["options"].as_array().into_iter().flatten().filter(|o| o["id"] == finish::TARGET || o["id"] == "how").cloned().collect();
    if !facts.dirty().is_empty() {
        options.push(field("commitMessage", COMMIT_FIRST_TITLE, &inputs.commit_message));
    }
    options.push(field("message", MESSAGE_TITLE, &message));
    plan["options"] = json!(options);
    Ok(plan)
}

fn how(how: MergeHow) -> Map<String, Value> {
    let mut options = Map::new();
    options.insert("how".to_owned(), json!(how.name()));
    options
}

fn field(id: &str, title: &str, value: &str) -> Value {
    json!({ "id": id, "title": title, "kind": "multiline", "value": value, "required": true })
}

/// `text` as inline code, its backticks taken out.
fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'"))
}

/// The card's Markdown: the branch, the commits the current branch lacks, the uncommitted files.
fn details(git: &mut Git, facts: &Facts) -> Result<String, Value> {
    let mut out = format!("This conversation works in {} on the branch {}.\n", code(&worktree::folder(&facts.slug)), code(&facts.branch));
    if let (Some(target), Some(target_tip), Some(tip)) = (&facts.target, &facts.target_tip, &facts.tip) {
        let (commits, total) = finish::subjects(git, &[&format!("{target_tip}..{tip}")])?;
        if total == 0 {
            out.push_str(&format!("\nNo commit ahead of {}.\n", code(target)));
        } else {
            out.push_str(&format!("\n**{total} commit{}** ahead of {}:\n", if total == 1 { "" } else { "s" }, code(target)));
            for subject in &commits {
                out.push_str(&format!("- {}\n", subject.replace('`', "'")));
            }
            if total > commits.len() {
                out.push_str(&format!("- … and {} more\n", total - commits.len()));
            }
        }
    }
    let dirty = facts.dirty();
    if dirty.is_empty() {
        out.push_str("\nNo uncommitted file.\n");
    } else {
        let n = dirty.len();
        out.push_str(&format!("\n**{n} uncommitted file{}**, which the dialog commits first or discards:\n", if n == 1 { "" } else { "s" }));
        for path in dirty.iter().take(SHOWN) {
            out.push_str(&format!("- {}\n", code(path)));
        }
        if n > SHOWN {
            out.push_str(&format!("- … and {} more\n", n - SHOWN));
        }
    }
    out.push_str("\nEach choice opens a dialog that says what it does before anything changes.");
    Ok(out)
}
