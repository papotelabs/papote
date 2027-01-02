//! The answer of `worktree.endPlan` (`finish.rs`): the dialog's Markdown summary, its warnings,
//! its blockers and its fields, in the core's shapes (`EndPlan`, `EndOption`). Read-only: what it
//! says comes from git, and the drafted messages call no model. A discard's plan has no field (the
//! action runs at once, `immediate`): its `loses` names the menu's title, its summary what goes.

use serde_json::{Value, json};

use crate::edit::TRAILER;
use crate::finish::{Action, Call, FILES_SHOWN, Facts, Inputs, TARGET, hidden_edits, ignored, lost_commits, subjects};
use crate::git::{Git, short};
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
    let message = sentence(refusal["message"].as_str().unwrap_or_default());
    json!({ "summary": format!("Git cannot end this worktree now. {message}"), "warnings": [], "blockers": [blocker(refusal)], "options": [] })
}

fn blocker(refusal: &Value) -> Value {
    json!({ "reason": refusal["reason"], "message": sentence(refusal["message"].as_str().unwrap_or_default()) })
}

/// A message as the end dialog shows it: a sentence, with a capital and a final period. The first
/// letter is raised only when the first word is a plain lower-case word, never a name (a path, a
/// `papote/…` branch, a remote's `owner/repo`); the messages of the end that open with a branch name
/// say "The branch …" first.
pub fn sentence(text: &str) -> String {
    let text = text.trim();
    let word = text.split(|c: char| c.is_whitespace() || c == ',' || c == ':').next().unwrap_or_default();
    let mut out = if !word.is_empty() && word.chars().all(|c| c.is_ascii_lowercase() || c == '\'') {
        let mut chars = text.chars();
        chars.next().map(|first| first.to_ascii_uppercase().to_string() + chars.as_str()).unwrap_or_default()
    } else {
        text.to_owned()
    };
    if !out.is_empty() && !out.ends_with(['.', '!', '?']) {
        out.push('.');
    }
    out
}

/// A refusal of `worktree.end` with its message as a sentence ([`sentence`]); any other answer as it is.
pub fn as_sentence(mut answer: Value) -> Value {
    if answer["ok"] != json!(true)
        && let Some(message) = answer["message"].as_str()
    {
        answer["message"] = json!(sentence(message));
    }
    answer
}

/// `text` as inline code, its backticks taken out.
pub(crate) fn code(text: &str) -> String {
    format!("`{}`", text.replace('`', "'"))
}

/// A Markdown list of `items`, then how many more there are.
pub(crate) fn bullets(out: &mut String, items: &[String], total: usize, as_code: bool) {
    for item in items {
        out.push_str(&format!("\n- {}", if as_code { code(item) } else { item.replace('`', "'") }));
    }
    if total > items.len() {
        out.push_str(&format!("\n- … and {} more", total - items.len()));
    }
    out.push('\n');
}

pub(crate) fn plural(n: usize, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// The uncommitted files, at most [`FILES_SHOWN`], after `one` (said of one file) or `many`.
pub(crate) fn uncommitted(out: &mut String, facts: &Facts, one: &str, many: &str) {
    let dirty = facts.dirty();
    if dirty.is_empty() {
        return;
    }
    let heading = if dirty.len() == 1 { one } else { many };
    out.push_str(&format!("\n**{}** {heading}:\n", plural(dirty.len(), "uncommitted file")));
    let shown: Vec<String> = dirty.iter().take(FILES_SHOWN).cloned().collect();
    bullets(out, &shown, dirty.len(), true);
}

pub(crate) fn text_field(id: &str, title: &str, kind: &str, value: &str) -> Value {
    json!({ "id": id, "title": title, "kind": kind, "value": value, "required": true })
}

/// The plan of `call`, whose checks found `blockers`.
pub fn plan(git: &mut Git, facts: &Facts, call: &Call, inputs: &Inputs, blockers: &[Value]) -> Result<Value, Value> {
    let mut warnings: Vec<String> = Vec::new();
    // `loses` is said for a discard only: the shell then shows its safe title when it is false.
    let (summary, options, loses) = match call.action {
        Action::Discard => discard(git, facts)?,
        Action::Merge => without_loses(merge(git, facts, inputs)?),
        Action::Push => without_loses(push(git, facts, inputs)?),
        Action::PullRequest => without_loses(crate::finish_pr_plan::plan(git, facts, inputs, &mut warnings)?),
    };
    if facts.stray && facts.folder.is_none() {
        warnings.push(format!("{} is there but is no worktree git lists any more: ending deletes it", worktree::folder(&facts.slug)));
    }
    let mut answer = json!({ "summary": summary, "warnings": warnings, "blockers": blockers.iter().map(blocker).collect::<Vec<_>>(), "options": options });
    if let Some(loses) = loses {
        answer["loses"] = json!(loses);
    }
    Ok(answer)
}

fn without_loses((summary, options): (String, Vec<Value>)) -> (String, Vec<Value>, Option<bool>) {
    (summary, options, None)
}

/// The discard's summary, no field, and whether it loses work.
fn discard(git: &mut Git, facts: &Facts) -> Result<(String, Vec<Value>, Option<bool>), Value> {
    let folder = worktree::folder(&facts.slug);
    if facts.folder.is_none() && facts.tip.is_none() && !facts.stray {
        let summary = format!("The worktree {} and its branch {} are already gone: ending removes what is left of them.\n", code(&folder), code(&facts.branch));
        return Ok((summary, Vec::new(), Some(false)));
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
    uncommitted(&mut out, facts, "is lost", "are lost");
    let ignored_total = deleted_ignored(git, facts, &mut out)?;
    if let Some(tip) = &facts.tip {
        out.push_str(&format!(
            "\nIts last commit is {}: {} restores the branch until git collects it.\n",
            code(short(tip)),
            code(&format!("git branch {} {tip}", facts.branch))
        ));
    }
    let hidden = hidden_edits(git, facts)?;
    if hidden {
        out.push_str(
            "\nSome tracked files are marked assume-unchanged or skip-worktree: git status cannot tell whether they hold edits, so they count as lost.\n",
        );
    }
    if facts.stray {
        out.push_str("\nThe folder is no worktree git lists any more: git cannot say what it holds, so its files count as lost.\n");
    }
    let loses = lost > 0 || !facts.dirty().is_empty() || ignored_total > 0 || hidden || facts.stray;
    if !loses {
        out.push_str("\nNothing is lost: every commit is on another branch, and there is no uncommitted or ignored file.\n");
    }
    // No field: the manifest marks discard `immediate`, so the shell runs it with no dialog; the
    // menu still reads `loses` for its title.
    Ok((out, Vec::new(), Some(loses)))
}

/// Says which ignored files and folders of the worktree (build output, dependencies, local
/// settings) go with its folder, which every action removes: their count.
pub(crate) fn deleted_ignored(git: &mut Git, facts: &Facts, out: &mut String) -> Result<usize, Value> {
    let (shown, total) = ignored(git, facts)?;
    if total > 0 {
        out.push_str(&format!(
            "\n**{}** (build output, dependencies, local settings) {} deleted with the folder:\n",
            plural(total, "ignored file or folder"),
            if total == 1 { "is" } else { "are" }
        ));
        bullets(out, &shown, total, true);
    }
    Ok(total)
}

/// The words of each way of joining, into `target`.
fn way(how: MergeHow, target: &str) -> String {
    match how {
        MergeHow::Squash => "as one squash commit".to_owned(),
        MergeHow::Rebase => format!("by rebasing its commits onto {} in the worktree", code(target)),
        MergeHow::Merge => "with a merge commit".to_owned(),
    }
}

fn merge(git: &mut Git, facts: &Facts, inputs: &Inputs) -> Result<(String, Vec<Value>), Value> {
    let target = facts.target.as_deref().unwrap_or("the current branch");
    let mut out = format!(
        "Brings {} into {}, the workspace's current branch, {}, then removes the worktree and the branch.\n",
        code(&facts.branch),
        code(target),
        way(inputs.how, target)
    );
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
    if inputs.how == MergeHow::Squash {
        uncommitted(&mut out, facts, "goes into the squash commit", "go into the squash commit");
    } else {
        let then = "committed first, with the commit message of the uncommitted files";
        uncommitted(&mut out, facts, &format!("is {then}"), &format!("are {then}"));
    }
    deleted_ignored(git, facts, &mut out)?;
    out.push_str(&format!(
        "\nOnly a fast-forward touches the workspace folder: a conflict is refused and changes nothing there. Nothing reaches a remote: push {} from the Git tab.\n",
        code(target)
    ));
    let choices: Vec<Value> = MergeHow::ALL.iter().map(|how| json!({ "id": how.name(), "title": choice_title(*how, target) })).collect();
    let mut options = Vec::new();
    // One choice: what the person saw, sent back as it is, and refused at the end when it moved.
    if let (Some(value), Some(tip)) = (facts.target_choice(), &facts.target_tip) {
        let title = format!("{target} at {}", short(tip));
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
    uncommitted(&mut out, facts, "is committed first, with the commit message below", "are committed first, with the commit message below");
    deleted_ignored(git, facts, &mut out)?;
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
