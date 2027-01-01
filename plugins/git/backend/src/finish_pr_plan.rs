//! The plan of the end action **pull-request** (`finish_pr.rs`): the dialog's summary and its
//! fields, in this order: the commit message of the uncommitted files, the remote, the branch
//! name, the pull request's title, its base, draft and description. The core takes six fields at
//! most: the remote is offered only when there is a choice and no commit message takes its place
//! (a warning then names the remote), and neither the remote nor the name once the branch tracks
//! a GitHub branch (pushed already).

use serde_json::{Value, json};

use crate::finish::{Facts, Inputs};
use crate::finish_plan::{bullets, code, deleted_ignored, plural, remote_choices, text_field, uncommitted};
use crate::finish_pr::PullInputs;
use crate::git::Git;

/// The most fields the core's dialog takes.
const MAX_FIELDS: usize = 6;

/// The summary and the fields; `warnings` gets what the person should know first.
pub fn plan(git: &mut Git, facts: &Facts, inputs: &Inputs, warnings: &mut Vec<String>) -> Result<(String, Vec<Value>), Value> {
    let Some(pull) = &inputs.pull else { return Ok((String::new(), Vec::new())) };
    let remote = inputs.remote.as_deref().unwrap_or("a remote");
    let on = pull.repository.as_deref().map_or_else(|| "GitHub".to_owned(), |r| format!("github.com/{r}"));
    let base = if pull.base.is_empty() { "the default branch".to_owned() } else { code(&pull.base) };
    let mut out = if pull.upstream {
        format!(
            "{} is on {} as {} already (its upstream): it is pushed again only when the remote lacks it or has it at another commit, never forced. Then a pull request into {base} is opened on {on}, and the worktree is removed. The local branch stays.\n",
            code(&facts.branch),
            code(remote),
            code(&inputs.name)
        )
    } else {
        format!(
            "Pushes {} to {} as {}, sets it as the branch's upstream, opens a pull request into {base} on {on}, then removes the worktree. The local branch stays. The push is never forced: if the remote branch has other commits, nothing happens.\n",
            code(&facts.branch),
            code(remote),
            code(&inputs.name)
        )
    };
    if let Some(tip) = &facts.tip {
        let (commits, total) = crate::finish::subjects(git, &[tip.as_str(), "--not", "--remotes"])?;
        if total > 0 {
            out.push_str(&format!("\n**{}** no remote branch has yet:\n", plural(total, "commit")));
            bullets(&mut out, &commits, total, false);
        }
    }
    uncommitted(&mut out, facts, "is committed first, with the commit message below", "are committed first, with the commit message below");
    deleted_ignored(git, facts, &mut out)?;
    out.push_str(&format!(
        "\nIf a pull request from {} into {base} is open already, it is used and the conversation ends. If GitHub refuses the pull request, nothing ends: the branch stays pushed, and pressing the action again does not push it again.\n",
        code(&inputs.name)
    ));
    let options = fields(facts, inputs, pull, warnings);
    Ok((out, options))
}

/// The dialog's fields, at most [`MAX_FIELDS`].
fn fields(facts: &Facts, inputs: &Inputs, pull: &PullInputs, warnings: &mut Vec<String>) -> Vec<Value> {
    let dirty = !facts.dirty().is_empty();
    let mut options = Vec::new();
    if dirty {
        options.push(text_field("commitMessage", "Commit message of the uncommitted files", "multiline", &inputs.commit_message));
    }
    if !pull.upstream {
        let choices = remote_choices(&inputs.remotes, inputs.remote.as_deref()).filter(|names| names.len() > 1);
        match choices {
            Some(_) if dirty => {
                if let Some(remote) = &inputs.remote {
                    warnings.push(format!(
                        "Pushes to {remote}: with uncommitted files the dialog has no room to choose the remote. To push to another one, commit the files in the worktree first"
                    ));
                }
            }
            Some(names) => {
                let value = inputs.remote.as_ref().filter(|r| names.contains(r)).unwrap_or(&names[0]);
                let choices: Vec<Value> = names.iter().map(|name| json!({ "id": name, "title": name })).collect();
                options.push(json!({ "id": "remote", "title": "Remote", "kind": "choice", "value": value, "choices": choices }));
            }
            None => {}
        }
        options.push(text_field("branch", "Branch name", "text", &inputs.name));
    }
    options.push(text_field("title", "Pull request title", "text", &pull.title));
    if let Some(base) = base_field(pull) {
        options.push(base);
    }
    options.push(json!({ "id": "draft", "title": "Open as a draft", "kind": "check", "value": pull.draft }));
    options.push(json!({ "id": "description", "title": "Description", "kind": "multiline", "value": pull.body }));
    options.truncate(MAX_FIELDS);
    options
}

/// The base's choice, the default branch marked; its value always among the choices. None when
/// no base is known (a blocker says so).
fn base_field(pull: &PullInputs) -> Option<Value> {
    if pull.base.is_empty() {
        return None;
    }
    let mut names = pull.bases.clone();
    if !names.contains(&pull.base) {
        if names.len() >= 20 {
            names.pop();
        }
        names.push(pull.base.clone());
    }
    let title = |name: &String| if pull.default_base.as_ref() == Some(name) { format!("{name} (default)") } else { name.clone() };
    let choices: Vec<Value> = names.iter().map(|name| json!({ "id": name, "title": title(name) })).collect();
    Some(json!({ "id": "base", "title": "Base branch", "kind": "choice", "value": pull.base, "choices": choices }))
}
