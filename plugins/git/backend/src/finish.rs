//! The end actions of a conversation's worktree (wiki: Git plugin › Ending a conversation; Core
//! slot handlers › End actions): the core calls `worktree.endPlan` when the end dialog opens or
//! an option changes, which changes nothing, and `worktree.end` once the person confirms. Three
//! actions, declared in the manifest's `end` list:
//! - **discard** removes the worktree and its branch `papote/<slug>` (`--force`): the plan counts
//!   what is lost and gives the hash that restores the branch, and asks for **I understand**;
//! - **merge** brings the branch into the main checkout's current branch, whichever it is
//!   (`merge.rs`), then removes the worktree and the branch;
//! - **push** pushes the branch to a remote under a name the person picks, sets its upstream and
//!   removes the worktree; the local branch stays.
//!
//! Uncommitted files of the worktree are committed first, as the person, with a message the plan
//! drafts from git alone and the person edits; a squash merge takes them into its one commit.
//! Every action reads the same [`Facts`] and runs the same checks, in the wiki's order (the folder
//! is the conversation's and is there, the config is clean, then the action's own); a refusal
//! changed nothing, or says what was committed first. A refusal is `{ ok: false, reason, message }`.
//!
//! Both act only on a worktree whose record entry names the calling conversation: a saved folder
//! of another conversation, or one the record does not know, is `gone`.
//!
//! `end` is safe to repeat: with the folder already gone, discard removes what is left, and merge
//! and push still read the branch. A merge whose fast-forward worked but whose folder could not be
//! removed marks its record `merged`, so pressing the action again finishes the removal; once the
//! worktree is removed its entry is a tombstone, and any action again answers that it ended.

use serde_json::{Map, Value, json};

use papote_plugin_sdk::{Args, RpcError};

use crate::branches;
use crate::finish_end;
use crate::finish_plan;
use crate::git::{Git, WORKSPACE, open_repo};
use crate::limits::{Limits, MergeHow};
use crate::merge;
use crate::network;
use crate::paths::clip;
use crate::status;
use crate::switch::{check_name, not_run, refusal};
use crate::worktree::{self, Failure};

/// What ending with an action would do.
pub const PLAN: &str = "worktree.endPlan";
pub const END: &str = "worktree.end";
/// Both, by name.
pub const NAMES: [&str; 2] = [PLAN, END];
/// The time `end`'s git commands share: under the core's 120 s (`END_TIMEOUT`).
pub const END_MS: u64 = 115_000;
/// The most commits and files a plan, a draft or a message lists by name.
pub const SHOWN: usize = 20;
/// The most uncommitted files the plan lists (wiki: at most 50, with a count).
pub const FILES_SHOWN: usize = 50;

/// The merge plan's field that binds the end to the target the person saw: one choice,
/// `<branch> <tip>` (a branch name has no space), sent back unchanged; `end` refuses
/// `target-moved` when the main checkout's current branch or its tip is another.
pub const TARGET: &str = "target";

/// One of the manifest's end actions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Discard,
    Merge,
    Push,
}

impl Action {
    /// The action of a manifest id.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "discard" => Some(Self::Discard),
            "merge" => Some(Self::Merge),
            "push" => Some(Self::Push),
            _ => None,
        }
    }
}

/// The params of `endPlan` and `end`: `{ conversation, path, action, options? }`.
pub struct Call {
    pub conversation: String,
    pub path: String,
    pub action: Action,
    pub options: Map<String, Value>,
}

/// Reads the params; a bad one is an invalid-params error.
pub fn call_of(params: &Value) -> Result<Call, RpcError> {
    let args = Args::new(params);
    let conversation = worktree::conversation_of(&args)?;
    let path = args.string("path").map_err(RpcError::invalid_params)?.to_owned();
    let action = args.string("action").map_err(RpcError::invalid_params)?;
    let action = Action::parse(action).ok_or_else(|| RpcError::invalid_params(format!("Git has no end action {:?}: discard, merge or push", clip(action))))?;
    let options = match params.get("options") {
        None | Some(Value::Null) => Map::new(),
        Some(Value::Object(map)) => map.clone(),
        Some(_) => return Err(RpcError::invalid_params("options must be an object")),
    };
    Ok(Call { conversation, path, action, options })
}

/// The worktree as git lists it, read in its own folder.
pub struct Folder {
    /// Its name in the component.
    pub cwd: String,
    /// Its host path.
    pub host: String,
    /// The branch it has checked out (short name); None when detached.
    pub checked_out: Option<String>,
    /// Its changed, staged, untracked and conflicted files; ignored files are not counted.
    pub dirty: Vec<String>,
    /// A rebase, merge, cherry-pick or revert in progress in it.
    pub operation: Option<&'static str>,
}

/// What every action reads first.
pub struct Facts {
    /// The workspace folder's host path.
    pub workspace: String,
    pub slug: String,
    /// `papote/<slug>`.
    pub branch: String,
    /// The branch's last commit; None when it is gone.
    pub tip: Option<String>,
    /// The worktree, when git lists it at `.papote/work/<slug>` and its folder is there.
    pub folder: Option<Folder>,
    /// A folder at `.papote/work/<slug>` that is no worktree git lists.
    pub stray: bool,
    /// The main checkout's current branch (short name); None when HEAD is detached.
    pub target: Option<String>,
    pub target_tip: Option<String>,
    /// An operation in progress in the main checkout.
    pub main_operation: Option<&'static str>,
    /// The record's entry, which names the calling conversation (checked by [`gather`]).
    pub entry: Value,
}

impl Facts {
    pub fn dirty(&self) -> &[String] {
        self.folder.as_ref().map_or(&[], |f| f.dirty.as_slice())
    }

    /// The conversation's title when the folder was made, else the branch: a commit's subject.
    pub fn title(&self) -> String {
        let title = self.entry["title"].as_str().and_then(|t| t.lines().map(str::trim).find(|l| !l.is_empty()));
        title.map_or_else(|| self.branch.clone(), str::to_owned)
    }

    /// A merge already brought this branch in and only the removal is left (`merged` in the record).
    pub fn merged(&self) -> bool {
        self.entry["merged"] == json!(true)
    }

    /// The value of the merge plan's [`TARGET`] field: the current branch and its tip.
    pub fn target_choice(&self) -> Option<String> {
        Some(format!("{} {}", self.target.as_deref()?, self.target_tip.as_deref()?))
    }
}

/// The record's entry of the worktree at `path` when it is `conversation`'s (a tombstone
/// included); `gone` otherwise.
pub fn owned_entry(git: &Git, path: &str, conversation: &str) -> Result<(String, Value), Value> {
    let Some(slug) = worktree::slug_of_path(path) else {
        return Err(refusal("gone", format!("{} is not a worktree Git made (.papote/work/<name>): Git has nothing to end there", clip(path))));
    };
    match worktree::entry_of(&worktree::read_record(git), slug, conversation) {
        Some(entry) => Ok((slug.to_owned(), entry.clone())),
        None => Err(refusal("gone", format!("Git's record does not give {} to this conversation: Git ends only a conversation's own worktree", clip(path)))),
    }
}

/// A refusal of `worktree.rs` as an answer.
pub fn failed(failure: Failure) -> Value {
    refusal(failure.reason, failure.message)
}

/// The full hash `full` names, None when it names no commit.
pub fn commit_of(git: &mut Git, full: &str) -> Result<Option<String>, Value> {
    let output = git.run(&["rev-parse", "-q", "--verify", &format!("{full}^{{commit}}")], None).map_err(|m| not_run(git, m))?;
    Ok((output.exit_code == Some(0)).then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned()).filter(|s| !s.is_empty()))
}

/// Runs `run` in the worktree `folder` (`cwd` by its component name, `host` its host path), then
/// back in the main checkout.
pub fn in_folder<T>(git: &mut Git, cwd: &str, host: &str, workspace: &str, run: impl FnOnce(&mut Git) -> T) -> T {
    git.set_cwd(cwd, host);
    let out = run(git);
    git.set_cwd(WORKSPACE, workspace);
    out
}

/// Reads the facts of `conversation`'s worktree at the saved `path`, refusing what no action can
/// go on from: a repository Git cannot read, a config that runs a program, a path that is none of
/// Git's or not this conversation's, a worktree already removed.
pub fn gather(git: &mut Git, workspace: &str, path: &str, conversation: &str) -> Result<Facts, Value> {
    let main = open_repo(git, workspace, workspace).map_err(|r| refusal(r.kind.name(), r.message))?;
    worktree::check_config(git).map_err(failed)?;
    let (slug, entry) = owned_entry(git, path, conversation)?;
    if worktree::is_removed(&entry) {
        return Err(refusal("gone", format!("the worktree {} was removed already: there is nothing left to end", clip(path))));
    }
    let branch = worktree::branch(&slug);
    let tip = commit_of(git, &format!("refs/heads/{branch}"))?;
    let listed = worktree::list(git).map_err(failed)?;
    let there = git.host().exists(&format!("{WORKSPACE}/{}", worktree::folder(&slug)));
    let found = there && worktree::listed(&listed, workspace, &slug).is_some_and(|l| !l.prunable);
    let target = worktree::current_branch(git).map_err(failed)?;
    let target_tip = match &target {
        Some(name) => commit_of(git, &format!("refs/heads/{name}"))?,
        None => None,
    };
    let main_operation = status::operation(git, &main).filter(|kind| *kind != "bisect");
    let folder = if found { Some(read_folder(git, workspace, &slug)?) } else { None };
    Ok(Facts { workspace: workspace.to_owned(), slug, branch, tip, folder, stray: there && !found, target, target_tip, main_operation, entry })
}

fn read_folder(git: &mut Git, workspace: &str, slug: &str) -> Result<Folder, Value> {
    let cwd = format!("{WORKSPACE}/{}", worktree::folder(slug));
    let host = format!("{workspace}/{}", worktree::folder(slug));
    let (at, from) = (cwd.clone(), host.clone());
    in_folder(git, &at, &from, workspace, |git| {
        let repo = open_repo(git, workspace, &host).map_err(|r| refusal(r.kind.name(), r.message))?;
        // The agent may have written a config into its own worktree's scope.
        worktree::check_config(git).map_err(failed)?;
        let checked_out = worktree::current_branch(git).map_err(failed)?;
        let raw = git.ok(&["status", "--porcelain=v2", "-z", "--untracked-files=all"]).map_err(|m| not_run(git, m))?;
        let state = status::parse(&raw);
        let dirty = state.conflicts.iter().map(|c| c.path.clone()).chain(state.changes.iter().map(|c| c.path.clone())).collect();
        let operation = status::operation(git, &repo).filter(|kind| *kind != "bisect");
        Ok(Folder { cwd, host, checked_out, dirty, operation })
    })
}

/// What the person chose, or the defaults the plan drafts: the same values for the plan's
/// fields and for the end, so an option the call leaves out is the one the dialog showed.
pub struct Inputs {
    pub how: MergeHow,
    /// The squash or merge commit's message.
    pub message: String,
    /// The message of the "commit first" of the uncommitted files.
    pub commit_message: String,
    /// The remote to push to, None when there is none.
    pub remote: Option<String>,
    /// The repository's remotes.
    pub remotes: Vec<String>,
    /// The branch name on the remote.
    pub name: String,
    /// **I understand**, for discard.
    pub understand: bool,
    /// The [`TARGET`] the person confirmed, for merge; None when the call sent none.
    pub target: Option<String>,
}

fn text(options: &Map<String, Value>, id: &str) -> Option<String> {
    options.get(id).and_then(Value::as_str).map(str::to_owned)
}

/// The inputs of `call` over the drafts and the settings.
pub fn inputs(git: &mut Git, limits: &Limits, facts: &Facts, call: &Call) -> Result<Inputs, Value> {
    let how = call.options.get("how").and_then(Value::as_str).and_then(MergeHow::parse).unwrap_or(limits.worktree_merge);
    let mut inputs = Inputs {
        how,
        message: String::new(),
        commit_message: String::new(),
        remote: None,
        remotes: Vec::new(),
        name: text(&call.options, "branch").unwrap_or_else(|| facts.branch.clone()),
        understand: call.options.get("understand") == Some(&json!(true)),
        target: text(&call.options, TARGET),
    };
    let trailer = crate::gutter::conversation_id(&call.conversation);
    if call.action == Action::Merge && how != MergeHow::Rebase {
        let commits = match (&facts.target_tip, &facts.tip) {
            (Some(target), Some(tip)) => subjects(git, &[&format!("{target}..{tip}")])?,
            _ => (Vec::new(), 0),
        };
        let files = if how == MergeHow::Squash { listed(facts.dirty()) } else { (Vec::new(), 0) };
        let draft = finish_plan::draft(&facts.title(), &[("Commits:", &commits), ("Uncommitted files:", &files)], trailer);
        inputs.message = text(&call.options, "message").unwrap_or(draft);
    }
    if !facts.dirty().is_empty() {
        let draft = finish_plan::draft(&facts.title(), &[("Files:", &listed(facts.dirty()))], trailer);
        inputs.commit_message = text(&call.options, "commitMessage").unwrap_or(draft);
    }
    if call.action == Action::Push {
        inputs.remotes = branches::remote_names(git).map_err(|m| not_run(git, m))?;
        let upstream = crate::edit::config_value(git, &format!("branch.{}.remote", facts.branch))?;
        let asked = text(&call.options, "remote");
        inputs.remote = asked
            .or(upstream.filter(|r| inputs.remotes.contains(r)))
            .or_else(|| inputs.remotes.iter().find(|r| *r == "origin").cloned())
            .or_else(|| inputs.remotes.first().cloned());
    }
    Ok(inputs)
}

/// The first [`SHOWN`] of `items`, and how many there are.
pub fn listed(items: &[String]) -> (Vec<String>, usize) {
    (items.iter().take(SHOWN).cloned().collect(), items.len())
}

/// The commits of `range` (rev-list arguments), newest first, as `<short hash> <subject>`: the
/// first [`SHOWN`] and how many there are.
pub fn subjects(git: &mut Git, range: &[&str]) -> Result<(Vec<String>, usize), Value> {
    let mut count = vec!["rev-list", "--count"];
    count.extend(range);
    let total = git.ok(&count).map_err(|m| not_run(git, m))?;
    let total: usize = String::from_utf8_lossy(&total).trim().parse().unwrap_or(0);
    if total == 0 {
        return Ok((Vec::new(), 0));
    }
    let shown = SHOWN.to_string();
    let mut log = vec!["log", "--format=%h %s", "-n", &shown];
    log.extend(range);
    let out = git.ok(&log).map_err(|m| not_run(git, m))?;
    Ok((String::from_utf8_lossy(&out).lines().map(str::to_owned).collect(), total))
}

/// The commits of the branch that no other branch, remote branch or tag holds: what a discard loses.
pub fn lost_commits(git: &mut Git, facts: &Facts) -> Result<(Vec<String>, usize), Value> {
    let Some(tip) = &facts.tip else { return Ok((Vec::new(), 0)) };
    let exclude = format!("--exclude={}", facts.branch);
    subjects(git, &[tip.as_str(), "--not", &exclude, "--branches", "--remotes", "--tags"])
}

/// The ignored files and folders of the worktree's folder (a folder counted once, as `name/`),
/// which a discard deletes with it: the first [`SHOWN`] and how many there are.
pub fn ignored(git: &mut Git, facts: &Facts) -> Result<(Vec<String>, usize), Value> {
    let Some(folder) = &facts.folder else { return Ok((Vec::new(), 0)) };
    in_folder(git, &folder.cwd, &folder.host, &facts.workspace, |git| {
        let out = git.ok(&["ls-files", "-z", "--others", "--ignored", "--exclude-standard", "--directory"]).map_err(|m| not_run(git, m))?;
        let all: Vec<String> = String::from_utf8_lossy(&out).split('\0').filter(|p| !p.is_empty()).map(str::to_owned).collect();
        Ok(listed(&all))
    })
}

/// Whether the worktree has a tracked file marked `assume-unchanged` or `skip-worktree`: `git
/// status` does not list an edit of it, so a discard cannot know it loses nothing.
pub fn hidden_edits(git: &mut Git, facts: &Facts) -> Result<bool, Value> {
    let Some(folder) = &facts.folder else { return Ok(false) };
    in_folder(git, &folder.cwd, &folder.host, &facts.workspace, |git| {
        let out = git.run(&["ls-files", "-v", "-z"], None).map_err(|m| not_run(git, m))?;
        if out.exit_code != Some(0) {
            return Err(not_run(git, crate::git::failure("ls-files", &out)));
        }
        // A listing cut short may hold a flagged entry in the part that was dropped.
        Ok(out.dropped > 0 || hidden_flagged(&out.stdout))
    })
}

/// Whether `git ls-files -v -z` output has an entry tagged `assume-unchanged` (a lowercase
/// letter) or `skip-worktree` (`S`).
fn hidden_flagged(output: &[u8]) -> bool {
    output.split(|b| *b == 0).any(|entry| entry.first().is_some_and(|tag| tag.is_ascii_lowercase() || *tag == b'S'))
}

/// The commits of the branch the target lacks.
pub fn ahead(git: &mut Git, facts: &Facts) -> Result<usize, Value> {
    let (Some(target), Some(tip)) = (&facts.target_tip, &facts.tip) else { return Ok(0) };
    let out = git.ok(&["rev-list", "--count", &format!("{target}..{tip}")]).map_err(|m| not_run(git, m))?;
    Ok(String::from_utf8_lossy(&out).trim().parse().unwrap_or(0))
}

/// Why `action` cannot run now, in the wiki's order; empty when it can. The plan shows them all,
/// `end` refuses with the first.
pub fn blockers(git: &mut Git, facts: &Facts, action: Action, inputs: &Inputs) -> Result<Vec<Value>, Value> {
    let mut out = Vec::new();
    if action != Action::Discard && facts.tip.is_none() {
        out.push(refusal(
            "gone",
            format!("the branch {} is gone, and with it the work to {}", facts.branch, if action == Action::Merge { "merge" } else { "push" }),
        ));
        return Ok(out);
    }
    if let Some(folder) = &facts.folder {
        if folder.checked_out.as_deref() != Some(facts.branch.as_str()) {
            let now = folder.checked_out.as_deref().map_or_else(|| "a detached HEAD".to_owned(), |b| format!("the branch {b}"));
            out.push(refusal(
                "branch-changed",
                format!(
                    "the worktree has {now} checked out, not {}: switch it back (git switch {} in the worktree), then end again",
                    facts.branch, facts.branch
                ),
            ));
        }
        if action != Action::Discard
            && let Some(kind) = folder.operation
        {
            out.push(refusal(
                "operation",
                format!("a {kind} is in progress in the worktree: finish it or abort it there (git {kind} --continue or --abort) first"),
            ));
        }
    }
    match action {
        Action::Discard => {}
        Action::Merge => merge_blockers(git, facts, inputs, &mut out)?,
        Action::Push => push_blockers(git, inputs, &mut out)?,
    }
    Ok(out)
}

fn merge_blockers(git: &mut Git, facts: &Facts, inputs: &Inputs, out: &mut Vec<Value>) -> Result<(), Value> {
    let Some(target) = &facts.target else {
        out.push(refusal("no-target", "the workspace's HEAD is detached, so there is no current branch to merge into: switch to a branch first"));
        return Ok(());
    };
    if let Some(kind) = facts.main_operation {
        out.push(refusal(
            "operation",
            format!("a {kind} is in progress in the workspace folder: finish it or abort it (git {kind} --continue or --abort) first"),
        ));
    }
    if facts.folder.is_none() && inputs.how == MergeHow::Rebase {
        out.push(refusal("gone", "the worktree's folder is gone, and a rebase runs there: choose a squash or a merge commit"));
    }
    if facts.dirty().is_empty() && !facts.merged() && ahead(git, facts)? == 0 {
        out.push(refusal(
            "nothing-to-merge",
            format!(
                "{} has no commit that {target} lacks and no uncommitted file: there is nothing to merge (End and discard removes the worktree)",
                facts.branch
            ),
        ));
    }
    Ok(())
}

fn push_blockers(git: &mut Git, inputs: &Inputs, out: &mut Vec<Value>) -> Result<(), Value> {
    match &inputs.remote {
        None => out.push(refusal("no-remote", "this repository has no remote to push to: add one (git remote add origin <https URL>) first")),
        Some(remote) if !inputs.remotes.contains(remote) => out.push(refusal("no-remote", format!("there is no remote named {}", clip(remote)))),
        Some(remote) => {
            let urls = network::urls(git, remote, true).map_err(|m| not_run(git, m))?;
            out.extend(network::push_refusal(&urls, remote));
        }
    }
    if let Err(answer) = check_name(git, &inputs.name) {
        out.push(answer);
    }
    Ok(())
}

/// `worktree.endPlan`: what ending with the action would do; changes nothing.
pub fn plan(git: &mut Git, workspace: &str, limits: &Limits, params: &Value) -> Result<Value, RpcError> {
    let call = call_of(params)?;
    let planned = gather(git, workspace, &call.path, &call.conversation).and_then(|facts| {
        let inputs = inputs(git, limits, &facts, &call)?;
        let blockers = blockers(git, &facts, call.action, &inputs)?;
        finish_plan::plan(git, &facts, &call, &inputs, &blockers)
    });
    Ok(planned.unwrap_or_else(|refusal| finish_plan::refused(&refusal)))
}

/// `worktree.end`: does the action. `{ ok: true, removed, message, warnings }` or a refusal.
pub fn end(git: &mut Git, workspace: &str, limits: &Limits, params: &Value) -> Result<Value, RpcError> {
    let call = call_of(params)?;
    Ok(run(git, workspace, limits, &call))
}

/// Ends the worktree at `call.path` with `call.action` and `call.options`, as the person chose:
/// the facts read again, the checks run again, then the action: the answer of `worktree.end`. A
/// worktree this conversation already ended answers so, removed.
fn run(git: &mut Git, workspace: &str, limits: &Limits, call: &Call) -> Value {
    git.set_timeout(u32::try_from(END_MS).unwrap_or(u32::MAX));
    if let Ok((slug, entry)) = owned_entry(git, &call.path, &call.conversation)
        && worktree::is_removed(&entry)
    {
        let how = entry["ended"].as_str().unwrap_or("removed");
        return finish_end::done(format!("The worktree {slug} was ended already ({how})"), Vec::new());
    }
    let answer = (|| {
        let facts = gather(git, workspace, &call.path, &call.conversation)?;
        let inputs = inputs(git, limits, &facts, call)?;
        if let Some(first) = blockers(git, &facts, call.action, &inputs)?.into_iter().next() {
            return Err(first);
        }
        match call.action {
            Action::Discard => finish_end::discard(git, &facts, &inputs),
            Action::Merge => merge::merge(git, limits, &facts, &inputs),
            Action::Push => finish_end::push(git, limits, &facts, &inputs),
        }
    })();
    answer.unwrap_or_else(|refusal| refusal)
}

#[cfg(test)]
mod hidden_tests {
    use super::hidden_flagged;

    #[test]
    fn flags_assume_unchanged_and_skip_worktree_entries() {
        assert!(!hidden_flagged(b"H a.txt\0H dir/b.txt\0"));
        assert!(hidden_flagged(b"H a.txt\0h tracked.txt\0"));
        assert!(hidden_flagged(b"S skipped.txt\0"));
        assert!(!hidden_flagged(b""));
    }
}
