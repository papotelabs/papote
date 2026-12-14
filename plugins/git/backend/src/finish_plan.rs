//! The answer of `worktree.endPlan` (`finish.rs`): the dialog's Markdown summary, its warnings,
//! its blockers and its fields, in the core's shapes (`EndPlan`, `EndOption`). Read-only: what it
//! says comes from git, and the drafted messages call no model.

use serde_json::{Value, json};

use crate::edit::TRAILER;
use crate::finish::{Action, Call, FILES_SHOWN, Facts, Inputs, TARGET, ignored, lost_commits, subjects};
use crate::git::Git;
use crate::limits::MergeHow;
use crate::worktree;

/// The most choices of a field (the core's bound).
const MAX_CHOICES: usize = 20;

/// A drafted commit message: `subject`, a section per heading that has items (with a count of
/// those not named), and the `Papote-Conversation` trailer.
pub fn draft(subject: &str, sections: &[(&str, &(Vec<String>, usize))], trailer: Option<&str>) -> String {
    let mut text = subject.to_owned();
    for (heading, (items, total)) in sections {
        if items.is_empty() {
            continue;
        }
        text.push_str("\n\n");
        text.push_str(heading);
        for item in items {
            text.push_str("\n- ");
            text.push_str(item);
        }
        if *total > items.len() {
            text.push_str(&format!("\n- … and {} more", total - items.len()));
        }
    }
    if let Some(id) = trailer {
        text.push_str(&format!("\n\n{TRAILER}: {id}"));
    }
    text
}

/// The plan when Git cannot go on at all: the refusal as its one blocker.
pub fn refused(refusal: &Value) -> Value {
    let message = refusal["message"].as_str().unwrap_or_default();
    json!({ "summary": format!("Git cannot end this worktree now: {message}"), "warnings": [], "blockers": [blocker(refusal)], "options": [] })
}

fn blocker(refusal: &Value) -> Value {
    json!({ "reason": refusal["reason"], "message": refusal["message"] })
}

/// `text` as inline code, its backticks taken out.
fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'"))
}

/// A Markdown list of `items`, then how many more there are.
fn bullets(out: &mut String, items: &[String], total: usize, as_code: bool) {
    for item in items {
        out.push_str(&format!("\n- {}", if as_code { code(item) } else { item.replace('`', "'") }));
    }
    if total > items.len() {
        out.push_str(&format!("\n- … and {} more", total - items.len()));
    }
    out.push('\n');
}

fn plural(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// The uncommitted files, at most [`FILES_SHOWN`], after `heading`.
fn uncommitted(out: &mut String, facts: &Facts, heading: &str) {
    let dirty = facts.dirty();
    if dirty.is_empty() {
        return;
    }
    out.push_str(&format!("\n**{}** {heading}:\n", plural(dirty.len(), "uncommitted file")));
    let shown: Vec<String> = dirty.iter().take(FILES_SHOWN).cloned().collect();
    bullets(out, &shown, dirty.len(), true);
}

fn text_field(id: &str, title: &str, kind: &str, value: &str) -> Value {
    json!({ "id": id, "title": title, "kind": kind, "value": value, "required": true })
}

/// What a merge plan's summary describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Summary {
    /// The way of joining the call chose: the end dialog asks for the plan again when **How**
    /// changes.
    Chosen,
    /// Every way of joining: `git.finish`'s static plan, which the dialog shows as it is
    /// whichever **How** the person picks.
    EveryWay,
}

/// The plan of `call`, whose checks found `blockers`.
pub fn plan(git: &mut Git, facts: &Facts, call: &Call, inputs: &Inputs, blockers: &[Value], summary: Summary) -> Result<Value, Value> {
    let mut warnings: Vec<String> = Vec::new();
    let (summary, options) = match call.action {
        Action::Discard => discard(git, facts, inputs)?,
        Action::Merge => merge(git, facts, inputs, summary)?,
        Action::Push => push(git, facts, inputs)?,
    };
    if facts.stray && facts.folder.is_none() {
        warnings.push(format!("{} is there but is no worktree git lists: Git leaves it", worktree::folder(&facts.slug)));
    }
    Ok(json!({ "summary": summary, "warnings": warnings, "blockers": blockers.iter().map(blocker).collect::<Vec<_>>(), "options": options }))
}

fn discard(git: &mut Git, facts: &Facts, inputs: &Inputs) -> Result<(String, Vec<Value>), Value> {
    let folder = worktree::folder(&facts.slug);
    if facts.folder.is_none() && facts.tip.is_none() {
        let summary = format!("The worktree {} and its branch {} are already gone: ending removes what is left of them.\n", code(&folder), code(&facts.branch));
        return Ok((summary, Vec::new()));
    }
    let mut out = format!("Removes the worktree {} and its branch {}.\n", code(&folder), code(&facts.branch));
    let (commits, lost) = lost_commits(git, facts)?;
    if lost > 0 {
        out.push_str(&format!(
            "\n**{}** that no other branch, remote branch or tag holds {} lost:\n",
            plural(lost, "commit"),
            if lost == 1 { "is" } else { "are" }
        ));
        bullets(&mut out, &commits, lost, false);
    }
    uncommitted(&mut out, facts, "are lost");
    let (ignored, ignored_total) = ignored(git, facts)?;
    if ignored_total > 0 {
        out.push_str(&format!(
            "\n**{}** (build output, dependencies, local settings) {} deleted with the folder:\n",
            plural(ignored_total, "ignored file or folder"),
            if ignored_total == 1 { "is" } else { "are" }
        ));
        bullets(&mut out, &ignored, ignored_total, true);
    }
    if let Some(tip) = &facts.tip {
        out.push_str(&format!(
            "\nIts last commit is {}: {} restores the branch until git collects it.\n",
            code(&tip[..tip.len().min(12)]),
            code(&format!("git branch {} {tip}", facts.branch))
        ));
    }
    let loses = lost > 0 || !facts.dirty().is_empty() || ignored_total > 0;
    if !loses {
        out.push_str("\nNothing is lost: every commit is on another branch, and there is no uncommitted or ignored file.\n");
    }
    let options = if loses {
        vec![json!({ "id": "understand", "title": "I understand this work is lost", "kind": "check", "value": inputs.understand, "required": true })]
    } else {
        Vec::new()
    };
    Ok((out, options))
}

/// The words of each way of joining, into `target`.
fn way(how: MergeHow, target: &str) -> String {
    match how {
        MergeHow::Squash => "as one squash commit".to_owned(),
        MergeHow::Rebase => format!("by rebasing its commits onto {} in the worktree", code(target)),
        MergeHow::Merge => "with a merge commit".to_owned(),
    }
}

fn merge(git: &mut Git, facts: &Facts, inputs: &Inputs, summary: Summary) -> Result<(String, Vec<Value>), Value> {
    let target = facts.target.as_deref().unwrap_or("the current branch");
    let mut out = match summary {
        Summary::Chosen => format!(
            "Brings {} into {}, the workspace's current branch, {}, then removes the worktree and the branch.\n",
            code(&facts.branch),
            code(target),
            way(inputs.how, target)
        ),
        Summary::EveryWay => {
            let mut out = format!(
                "Brings {} into {}, the workspace's current branch, the way **How** says, then removes the worktree and the branch:\n",
                code(&facts.branch),
                code(target)
            );
            for how in MergeHow::ALL {
                out.push_str(&format!("\n- **{}**: {}", choice_title(how, target), way(how, target)));
            }
            out.push('\n');
            out
        }
    };
    if facts.merged() {
        out.push_str("\nIt was merged already: ending finishes removing the worktree.\n");
    }
    if let (Some(target_tip), Some(tip)) = (&facts.target_tip, &facts.tip) {
        let (commits, total) = subjects(git, &[&format!("{target_tip}..{tip}")])?;
        if total > 0 {
            out.push_str(&format!("\n**{}** ahead of {}:\n", plural(total, "commit"), code(target)));
            bullets(&mut out, &commits, total, false);
        }
    }
    let heading = match (summary, inputs.how) {
        (Summary::EveryWay, _) => "go into the squash commit with a squash, and are committed first otherwise",
        (Summary::Chosen, MergeHow::Squash) => "go into the squash commit",
        (Summary::Chosen, _) => "are committed first, with the commit message of the uncommitted files",
    };
    uncommitted(&mut out, facts, heading);
    out.push_str(&format!(
        "\nOnly a fast-forward touches the workspace folder: a conflict is refused and changes nothing there. Nothing reaches a remote: push {} from the Git tab.\n",
        code(target)
    ));
    let choices: Vec<Value> = MergeHow::ALL.iter().map(|how| json!({ "id": how.name(), "title": choice_title(*how, target) })).collect();
    let mut options = Vec::new();
    // One choice: what the person saw, sent back as it is, and refused at the end when it moved.
    if let (Some(value), Some(tip)) = (facts.target_choice(), &facts.target_tip) {
        let title = format!("{target} at {}", &tip[..tip.len().min(7)]);
        options.push(json!({ "id": TARGET, "title": "Into", "kind": "choice", "value": value, "choices": [{ "id": value, "title": title }] }));
    }
    options.push(json!({ "id": "how", "title": "How", "kind": "choice", "value": inputs.how.name(), "choices": choices }));
    if !facts.dirty().is_empty() && inputs.how != MergeHow::Squash {
        options.push(text_field("commitMessage", "Commit message of the uncommitted files", "multiline", &inputs.commit_message));
    }
    if inputs.how != MergeHow::Rebase {
        options.push(text_field("message", "Commit message", "multiline", &inputs.message));
    }
    Ok((out, options))
}

fn choice_title(how: MergeHow, target: &str) -> String {
    match how {
        MergeHow::Squash => "Squash into one commit".to_owned(),
        MergeHow::Rebase => format!("Rebase onto {target}"),
        MergeHow::Merge => "Merge commit".to_owned(),
    }
}

fn push(git: &mut Git, facts: &Facts, inputs: &Inputs) -> Result<(String, Vec<Value>), Value> {
    let remote = inputs.remote.as_deref().unwrap_or("a remote");
    let mut out = format!(
        "Pushes {} to {} as {}, sets it as the branch's upstream, then removes the worktree. The local branch {} stays. The push is never forced.\n",
        code(&facts.branch),
        code(remote),
        code(&inputs.name),
        code(&facts.branch)
    );
    if let Some(tip) = &facts.tip {
        let (commits, total) = subjects(git, &[tip.as_str(), "--not", "--remotes"])?;
        if total > 0 {
            out.push_str(&format!("\n**{}** no remote branch has yet:\n", plural(total, "commit")));
            bullets(&mut out, &commits, total, false);
        }
    }
    uncommitted(&mut out, facts, "are committed first, with the commit message below");
    let mut options = Vec::new();
    if let Some(names) = remote_choices(&inputs.remotes, inputs.remote.as_deref()) {
        // The value is the remote the summary names whenever that one is a remote.
        let value = inputs.remote.as_ref().filter(|r| names.contains(r)).unwrap_or(&names[0]);
        let choices: Vec<Value> = names.iter().map(|name| json!({ "id": name, "title": name })).collect();
        options.push(json!({ "id": "remote", "title": "Remote", "kind": "choice", "value": value, "choices": choices }));
    }
    options.push(text_field("branch", "Branch name", "text", &inputs.name));
    if !facts.dirty().is_empty() {
        options.push(text_field("commitMessage", "Commit message of the uncommitted files", "multiline", &inputs.commit_message));
    }
    Ok((out, options))
}

/// The remote field's choices: at most [`MAX_CHOICES`] of `remotes`, `selected` (a remote the
/// plan names) always among them, so the field and the summary name the same one. None when
/// there is no remote.
pub fn remote_choices(remotes: &[String], selected: Option<&str>) -> Option<Vec<String>> {
    if remotes.is_empty() {
        return None;
    }
    let mut names: Vec<String> = remotes.iter().take(MAX_CHOICES).cloned().collect();
    if let Some(selected) = selected.filter(|s| remotes.iter().any(|r| r == s) && !names.iter().any(|n| n == s)) {
        names.pop();
        names.push(selected.to_owned());
    }
    Some(names)
}
