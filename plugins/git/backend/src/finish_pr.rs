//! The end action **pull-request** (`finish.rs`): commits what is uncommitted, pushes the branch
//! as **push** does, then opens a pull request on GitHub through `pull_request.rs`, and ends only
//! once GitHub has it.
//!
//! - **Only for GitHub.** The remotes it offers are those whose every URL (fetch and push) is an
//!   https one on github.com, of one repository. With none, its plan has the blocker `not-github`:
//!   the manifest's `end` list is static, so the action is always in the End menu and its dialog
//!   says why it cannot run.
//! - **A retry.** Once pushed, the branch tracks the remote branch (`-u`): the remote and the
//!   name are then fixed, the dialog no longer offers them, and `create_pull_request` pushes again
//!   only when the remote lacks the branch or has it at another commit.
//! - **Refused after the push.** The conversation stays: the refusal names the branch pushed and
//!   the remote, then GitHub's cause.
//! - **Open already.** A pull request from this head into this base that is open already ends it,
//!   with its number and page.
//! - **The pill.** `pull_request::create` attaches the pull request to the conversation as an
//!   item (`pr_meta.rs`), as for an agent's call. This is the core's `end` call, and the host
//!   takes the conversation from the End it is serving, never from the params; a refusal of the
//!   core is a warning of the end.

use serde_json::{Map, Value, json};

use crate::branches;
use crate::edit;
use crate::finish::{Call, Facts, Inputs, commit_of, push_blockers};
use crate::finish_end::{Mark, after_commit, commit_for_push, done, push_branch, remove_folder, update_record};
use crate::finish_read::{count, oldest_subjects};
use crate::git::{Git, open_repo, short};
use crate::github;
use crate::network;
use crate::paths::clip;
use crate::pull_request::{self, MAX_BODY, MAX_TITLE, PullArgs};
use crate::switch::{not_run, refusal};

/// The most remotes read for whether they are on GitHub, and the most base branches offered.
const MAX_LISTED: usize = 20;

/// What the pull request's fields hold: the person's values, or the plan's drafts.
pub struct PullInputs {
    pub title: String,
    /// The branch to merge into, on GitHub.
    pub base: String,
    /// The base's choices, the default branch first.
    pub bases: Vec<String>,
    /// The repository's default branch, as the remote's `HEAD` names it.
    pub default_base: Option<String>,
    pub draft: bool,
    /// Markdown.
    pub body: String,
    /// The branch already tracks a branch of a GitHub remote (an earlier push): the remote and
    /// the name are that one, and the push goes again only when the remote lacks the commit.
    pub upstream: bool,
    /// `owner/name` of the remote's repository.
    pub repository: Option<String>,
    /// The commits the base lacks, when the base's commit is known: Some(0) blocks.
    pub ahead: Option<usize>,
}

fn text(options: &Map<String, Value>, id: &str) -> Option<String> {
    options.get(id).and_then(Value::as_str).map(str::to_owned)
}

/// The repository every URL of `remote` names; Err with the refusal when one is not https on
/// github.com, or there are two.
pub fn repository_of(git: &mut Git, remote: &str) -> Result<Result<github::Repository, Value>, Value> {
    let mut urls = network::urls(git, remote, false).map_err(|m| not_run(git, m))?;
    urls.extend(network::urls(git, remote, true).map_err(|m| not_run(git, m))?);
    Ok(github::repository_of(&urls, remote))
}

/// The remotes a pull request can be opened from, by name: every URL on github.com over https.
pub fn github_remotes(git: &mut Git) -> Result<Vec<String>, Value> {
    let mut names = branches::remote_names(git).map_err(|m| not_run(git, m))?;
    names.sort();
    let mut out = Vec::new();
    for name in names.into_iter().take(MAX_LISTED) {
        if repository_of(git, &name)?.is_ok() {
            out.push(name);
        }
    }
    Ok(out)
}

/// The pull-request inputs of `call` over `inputs` (whose commit message is drafted already):
/// the GitHub remotes, the remote and the name (fixed by the branch's upstream once pushed), the
/// base and its choices, the title, the description and the draft state.
pub fn inputs(git: &mut Git, facts: &Facts, call: &Call, inputs: &mut Inputs) -> Result<(), Value> {
    inputs.remotes = github_remotes(git)?;
    let upstream = edit::upstream_of(git, &facts.branch)?.filter(|(remote, _)| inputs.remotes.contains(remote));
    let fixed = upstream.is_some();
    if let Some((remote, merge)) = upstream {
        inputs.name = merge.strip_prefix("refs/heads/").unwrap_or(&merge).to_owned();
        inputs.remote = Some(remote);
    } else {
        inputs.remote =
            text(&call.options, "remote").or_else(|| inputs.remotes.iter().find(|r| *r == "origin").cloned()).or_else(|| inputs.remotes.first().cloned());
    }
    let remote = inputs.remote.clone().filter(|r| inputs.remotes.contains(r));
    let repository = match &remote {
        Some(remote) => repository_of(git, remote)?.ok().map(|r| r.slug()),
        None => None,
    };
    let (bases, default_base) = match &remote {
        Some(remote) => bases_of(git, remote, &inputs.name, facts.target.as_deref())?,
        None => (Vec::new(), None),
    };
    let base = text(&call.options, "base").filter(|b| !b.trim().is_empty()).or_else(|| bases.first().cloned()).unwrap_or_default();
    // The commits the pull request holds: those the base lacks, when its commit is known here.
    let base_tip = match &remote {
        Some(remote) if !base.is_empty() => commit_of(git, &format!("refs/remotes/{remote}/{base}"))?,
        _ => None,
    };
    let base_tip = base_tip.or_else(|| facts.target_tip.clone().filter(|_| facts.target.as_deref() == Some(base.as_str())));
    let (subjects, total, ahead) = match (&facts.tip, &base_tip) {
        (Some(tip), Some(base_tip)) => {
            let range = format!("{base_tip}..{tip}");
            let (subjects, total) = oldest_subjects(git, &[&range])?;
            (subjects, total, Some(count(git, &[&range])?))
        }
        (Some(tip), None) => {
            let (subjects, total) = oldest_subjects(git, &[tip.as_str(), "--not", "--remotes"])?;
            (subjects, total, None)
        }
        _ => (Vec::new(), 0, None),
    };
    let pending = (!facts.dirty().is_empty()).then(|| inputs.commit_message.lines().next().unwrap_or_default().trim().to_owned()).filter(|s| !s.is_empty());
    let title = subjects.first().cloned().or_else(|| pending.clone()).unwrap_or_else(|| facts.title());
    inputs.pull = Some(PullInputs {
        title: text(&call.options, "title").unwrap_or(title),
        base,
        bases,
        default_base,
        draft: call.options.get("draft") == Some(&json!(true)),
        body: text(&call.options, "description").unwrap_or_else(|| description(&subjects, total, pending.as_deref())),
        upstream: fixed,
        repository,
        ahead,
    });
    Ok(())
}

/// The drafted description: the branch's commit subjects as a list, oldest first, then the
/// subject of the commit of the uncommitted files.
pub fn description(subjects: &[String], total: usize, pending: Option<&str>) -> String {
    let mut lines: Vec<String> = subjects.iter().map(|s| format!("- {s}")).collect();
    if total > subjects.len() {
        lines.push(format!("- … and {} more", total - subjects.len()));
    }
    lines.extend(pending.map(|s| format!("- {s}")));
    lines.join("\n")
}

/// The base's choices on `remote` (its branches, the most recently committed first, without
/// `head`), the default branch first, and the default branch as the remote's `HEAD` names it.
/// With no such `HEAD`: the workspace's current branch, `main` or `master` when the remote has it.
fn bases_of(git: &mut Git, remote: &str, head: &str, target: Option<&str>) -> Result<(Vec<String>, Option<String>), Value> {
    let prefix = format!("refs/remotes/{remote}/");
    let out = git.ok(&["for-each-ref", "--sort=-committerdate", "--format=%(refname)", &prefix]).map_err(|m| not_run(git, m))?;
    let names: Vec<String> = String::from_utf8_lossy(&out)
        .lines()
        .filter_map(|l| l.trim().strip_prefix(&prefix))
        .filter(|n| *n != "HEAD" && *n != head && github::is_branch(n))
        .map(str::to_owned)
        .collect();
    let symbolic = git.run(&["symbolic-ref", "-q", "--end-of-options", &format!("{prefix}HEAD")], None).map_err(|m| not_run(git, m))?;
    let default_base = (symbolic.exit_code == Some(0))
        .then(|| String::from_utf8_lossy(&symbolic.stdout).trim().strip_prefix(&prefix).map(str::to_owned))
        .flatten()
        .filter(|n| names.contains(n));
    let first =
        default_base.clone().or_else(|| [target.unwrap_or_default(), "main", "master"].iter().find(|n| names.iter().any(|b| b == *n)).map(|n| (*n).to_owned()));
    let first = first.or_else(|| names.first().cloned()).or_else(|| target.filter(|t| *t != head).map(str::to_owned));
    let mut bases: Vec<String> = first.iter().cloned().collect();
    bases.extend(names.into_iter().filter(|n| Some(n) != first.as_ref()).take(MAX_LISTED.saturating_sub(1)));
    Ok((bases, default_base))
}

/// Why the pull request cannot be opened now: no remote on GitHub, the push's own blockers, a
/// base, a title or a description GitHub would refuse, nothing to merge.
pub fn blockers(git: &mut Git, facts: &Facts, inputs: &Inputs, out: &mut Vec<Value>) -> Result<(), Value> {
    let Some(pull) = &inputs.pull else { return Ok(()) };
    if inputs.remotes.is_empty() {
        out.push(refusal(
            "not-github",
            "Git opens a pull request only on github.com, for a remote reached over https, and this repository has none: End and push to a branch pushes to another host",
        ));
        return Ok(());
    }
    match &inputs.remote {
        Some(remote) if !inputs.remotes.contains(remote) && !network::urls(git, remote, false).map_err(|m| not_run(git, m))?.is_empty() => {
            out.extend(repository_of(git, remote)?.err());
        }
        _ => push_blockers(git, inputs, out)?,
    }
    let base = pull.base.as_str();
    if base.is_empty() {
        out.push(refusal("no-base", "there is no branch to open the pull request into: fetch the remote's branches first"));
    } else if !github::is_branch(base) {
        out.push(refusal("invalid-base", format!("{:?} is not a branch's name", clip(base))));
    } else if base == inputs.name {
        out.push(refusal("same-branch", format!("the pull request would merge {base} into itself: choose another base branch")));
    }
    let title = pull.title.trim();
    if title.is_empty() {
        out.push(refusal("empty-title", "the pull request's title is empty: say what it does"));
    } else if title.chars().count() > MAX_TITLE || title.chars().any(char::is_control) {
        out.push(refusal("invalid-title", format!("the pull request's title is one line of at most {MAX_TITLE} characters: put the rest in the description")));
    }
    if pull.body.len() > MAX_BODY || pull.body.contains('\0') {
        out.push(refusal("invalid-body", "the description has a NUL character or is over 60,000 bytes"));
    }
    if pull.ahead == Some(0) && facts.dirty().is_empty() {
        out.push(refusal(
            "no-changes",
            format!("{} has no commit that {base} lacks and no uncommitted file: there is nothing to open a pull request for", facts.branch),
        ));
    }
    Ok(())
}

/// Commits, pushes (unless the branch is on the remote already), opens the pull request, then
/// removes the worktree. A refusal after the push keeps the conversation and names the branch.
pub fn end(git: &mut Git, limits: &crate::limits::Limits, facts: &Facts, inputs: &Inputs, call: &Call) -> Result<Value, Value> {
    let Some(pull) = &inputs.pull else { return Err(refusal("failed", "the pull request's fields were not read")) };
    let (remote, committed) = commit_for_push(git, limits, facts, inputs)?;
    let committed = committed.as_deref();
    if !pull.upstream {
        push_branch(git, facts, &remote, &inputs.name, committed, pull_request::PUSH_MS)?;
    }
    let pushed = format!("{} was pushed to {remote} as {}", facts.branch, inputs.name);
    let workspace = facts.workspace.clone();
    let repo = open_repo(git, &workspace, &workspace).map_err(|r| after_commit(refusal(r.kind.name(), r.message), facts, committed))?;
    let body = pull.body.trim();
    let args = PullArgs {
        title: pull.title.trim(),
        body: (!body.is_empty()).then_some(body),
        base: Some(&pull.base),
        head: Some(&facts.branch),
        draft: pull.draft,
        conversation: Some(&call.conversation),
        auto_merge: None,
    };
    let answer = pull_request::create(git, &repo, &args).unwrap_or_else(|refusal| refusal);
    let mut warnings: Vec<String> = answer["warning"].as_str().map(clip).into_iter().collect();
    let (opened, page) = match (answer["ok"].as_bool(), answer["reason"].as_str()) {
        (Some(true), _) => (format!("Pull request #{} opened", answer["number"]), page(&answer)),
        (_, Some("exists")) => {
            warnings.clear();
            match page(&answer) {
                Some(_) => (format!("A pull request into {} was open already: #{}", pull.base, answer["number"]), page(&answer)),
                None => (format!("A pull request from {} into {} was open already on GitHub", inputs.name, pull.base), None),
            }
        }
        _ => {
            let reason = answer["reason"].as_str().filter(|r| !r.is_empty()).unwrap_or("failed");
            let cause = answer["message"].as_str().unwrap_or("GitHub did not say why");
            let message = format!(
                "{pushed}, but the pull request could not be opened, so the conversation and its worktree stay: {cause}. Press the action again once that is fixed: the push is not repeated"
            );
            return Err(after_commit(refusal(reason, message), facts, committed));
        }
    };
    // `create` attached the pull request's pill to the conversation being ended (the host knows
    // which: this is the core's `end` call); when the core said no, the person is told.
    if answer["conversationItem"]["attached"] == json!(false) {
        let why = answer["conversationItem"]["reason"].as_str().unwrap_or("the core did not say why");
        warnings.push(clip(&format!("The pull request's pill was not attached to the conversation: {why}")));
    }
    let opened = match &page {
        Some((_, url)) => format!("{opened}: {url}"),
        None => opened,
    };
    git.set_timeout(pull_request::PUSH_MS);
    remove_folder(git, facts, false).map_err(|mut refusal| {
        let said = refusal["message"].as_str().unwrap_or_default().to_owned();
        refusal["message"] = json!(format!("{opened}, but {said}"));
        refusal
    })?;
    update_record(git, facts, Mark::Removed("pull-request"), &mut warnings);
    let mut message = format!("{opened}. {pushed}; the worktree is removed and the local branch {} stays", facts.branch);
    if let Some(commit) = committed {
        message.push_str(&format!(" (the uncommitted files were committed as {})", short(commit)));
    }
    let mut answer = done(message, warnings);
    if let Some((number, url)) = page {
        answer["link"] = json!({ "title": format!("Pull request #{number}"), "url": url });
    }
    Ok(answer)
}

/// The pull request's number and page in `answer`, when it has both.
fn page(answer: &Value) -> Option<(u64, String)> {
    Some((answer["number"].as_u64()?, answer["url"].as_str()?.to_owned()))
}
