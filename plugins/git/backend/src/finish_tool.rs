//! The agent's `git.finish` (wiki: Git plugin › The agent's `git.finish` and its card): checks
//! that the calling conversation has a worktree of its own, then leaves a card in the
//! conversation and returns at once. The card (`conversation.card`, kind [`CARD`], drawn by
//! `views/finishCard.ts`) says what the worktree holds and links each end action to the end
//! dialog (the shell key `end=<action>`), which ends the conversation through the core's
//! `conversation.end` and this plugin's `worktree.end`, as the menu does.
//!
//! It never waits for the person: the runner serves one message at a time, so a tool that waited
//! would stall the whole plugin (the Git tab, other conversations' tools, their `worktree.end`)
//! for as long as the card went unanswered.
//!
//! - **Where.** Only in a conversation whose working folder (`_meta["papote/workingFolder"]`) is
//!   `.papote/work/<slug>` and whose record names that conversation (`papote/conversation`):
//!   anywhere else it refuses `not-a-worktree`.
//! - **What it answers.** `{ outcome: "asked", details }`: the person chooses on the card, the
//!   conversation ends once they confirm its dialog, the agent stops. Nothing the agent writes
//!   reaches git.

use papote_plugin_sdk::ToolResult;
use serde_json::{Value, json};

use crate::finish::{self, Action, Facts};
use crate::finish_plan::{bullets, code, plural};
use crate::git::{Git, WORKSPACE};
use crate::host::Host;
use crate::limits::Limits;
use crate::paths::relative_to;
use crate::worktree;

/// The tool's bare name.
pub const NAME: &str = "finish";
/// Its arguments.
pub const KEYS: [&str; 1] = ["action"];
/// The kind of its card, which the manifest's `conversation.card` draws.
pub const CARD: &str = "finish";
/// The card's actions, in the menu's titles, in their default order: the red discard last.
const CHOICES: [(&str, &str, &str, bool); 4] = [
    ("merge", "End and merge into the current branch", "git-merge", false),
    ("push", "End and push to a branch", "upload", false),
    (PULL_REQUEST, "End, push and open a pull request", "git-pull-request", false),
    ("discard", "End and discard", "trash-2", true),
];
/// The action the card lists only when a remote is on github.com over https.
const PULL_REQUEST: &str = "pull-request";
/// The discard's title and icon when it loses nothing (the manifest's `safeTitle`, `safeIcon`).
const SAFE_DISCARD: (&str, &str) = ("End and clean up", "brush");
/// What the agent reads.
const ASKED: &str = "The person chooses on the card how this conversation's worktree ends (merge, push, open a pull request or discard); each \
                     choice opens a form under the card that says what it does, and the conversation ends once they confirm it. Stop \
                     here: do not change the worktree any more, and do not call git.finish again unless the person asks.";

/// The schema of `git.finish`.
pub fn schema() -> Value {
    json!({
        "name": NAME,
        "description": "Offers the person to end this conversation's Git worktree: call it when the work is done, committed or \
                        ready to be (the dialog commits what is left). Leaves a card with End and merge into the current branch, \
                        End and push to a branch, End, push and open a pull request (only when a remote is on github.com over \
                        https), and End and discard, and returns at once with { outcome: \"asked\", details }: \
                        the person chooses on the card and the conversation ends once they confirm; stop working then. Refused \
                        in a conversation that has no worktree of its own. Use it instead of closing the conversation when it \
                        has a worktree.",
        "inputSchema": {
            "type": "object",
            "properties": {
                "action": { "type": "string", "enum": ["merge", "push", "pull-request", "discard"], "description": "The choice to show first; it decides nothing." },
            },
            "additionalProperties": false,
        },
    })
}

/// Runs `git.finish`: `arguments` checked against [`KEYS`] already, `meta` the call's `_meta`.
/// The result with its card; Err with the text the agent reads when it refuses.
pub fn call(host: &mut dyn Host, workspace: &str, limits: &Limits, arguments: &Value, meta: &Value) -> Result<ToolResult, String> {
    let first = match arguments.get("action") {
        None | Some(Value::Null) => None,
        Some(Value::String(id)) if Action::parse(id).is_some() => Some(id.clone()),
        Some(_) => return Err("action must be merge, push, pull-request or discard".to_owned()),
    };
    let mut git = Git::new(host, WORKSPACE, vec![workspace.to_owned()], limits.timeout_read_ms);
    let (path, conversation) = own_worktree(&git, workspace, meta)?;
    let facts = finish::gather(&mut git, workspace, &path, &conversation).map_err(|r| said(&r))?;
    // A discard that loses nothing reads as the manifest's safe title, as the menus show it.
    // A failed query is unknown, not safe: the discard keeps its danger title.
    let safe = crate::finish_end::discard_loses(&mut git, &facts).is_ok_and(|loses| !loses);
    // The pull request only with a remote on GitHub; a failed query leaves it out.
    let github = crate::finish_pr::github_remotes(&mut git).is_ok_and(|remotes| !remotes.is_empty());
    let mut actions: Vec<Value> = CHOICES
        .iter()
        .filter(|&&(id, ..)| id != PULL_REQUEST || github)
        .map(|&(id, title, icon, danger)| match id {
            "discard" if safe => json!({ "id": id, "title": SAFE_DISCARD.0, "icon": SAFE_DISCARD.1, "danger": false }),
            _ => json!({ "id": id, "title": title, "icon": icon, "danger": danger }),
        })
        .collect();
    if let Some(index) = first.and_then(|id| actions.iter().position(|a| a["id"] == id)) {
        let picked = actions.remove(index);
        actions.insert(0, picked);
    }
    let data = json!({
        "conversation": conversation,
        "branch": facts.branch,
        "folder": path,
        "target": facts.target,
        "details": details(&mut git, &facts).map_err(|r| said(&r))?,
        "actions": actions,
    });
    let fallback = format!("Git asks how to end the worktree {}: open the conversation's End menu", facts.branch);
    let answer = json!({ "outcome": "asked", "details": ASKED });
    Ok(ToolResult::json(&answer).with_card(CARD, data, fallback))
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

/// The card's Markdown: the branch, the commits the current branch lacks, the uncommitted files.
fn details(git: &mut Git, facts: &Facts) -> Result<String, Value> {
    let mut out = format!("This conversation works in {} on the branch {}.\n", code(&worktree::folder(&facts.slug)), code(&facts.branch));
    if let (Some(target), Some(target_tip), Some(tip)) = (&facts.target, &facts.target_tip, &facts.tip) {
        let (commits, total) = finish::subjects(git, &[&format!("{target_tip}..{tip}")])?;
        if total == 0 {
            out.push_str(&format!("\nNo commit ahead of {}.\n", code(target)));
        } else {
            out.push_str(&format!("\n**{}** ahead of {}:\n", plural(total, "commit"), code(target)));
            bullets(&mut out, &commits, total, false);
        }
    }
    let dirty = facts.dirty();
    if dirty.is_empty() {
        out.push_str("\nNo uncommitted file.\n");
    } else {
        out.push_str(&format!("\n**{}**, which the dialog commits first or discards:\n", plural(dirty.len(), "uncommitted file")));
        let (shown, total) = finish::listed(dirty);
        bullets(&mut out, &shown, total, true);
    }
    out.push_str("\nEach choice opens a form under this card that says what it does before anything changes.");
    Ok(out)
}
