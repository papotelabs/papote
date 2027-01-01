//! **End and merge into the current branch** (wiki: Git plugin › End and merge): brings a
//! worktree's branch `papote/<slug>` into the main checkout's current branch, whichever it is, as
//! one squash commit, by a rebase, or with a merge commit, then removes the worktree and the branch.
//!
//! A conflict is never left in the main checkout. `merge-tree --write-tree` and `commit-tree` only
//! write objects; a rebase runs in the worktree and is aborted there on a conflict; the one change
//! to the main checkout is a fast-forward (`fastforward.rs`): `read-tree -m -u`, which cannot
//! conflict and never stashes, then `update-ref` of the target branch from the tip the plan named.
//! It is refused when it would overwrite the person's uncommitted, untracked or ignored files
//! (`overwrite`), and when the target moved meanwhile (`target-moved`).

use serde_json::{Value, json};

use crate::edit::{self, MAX_MESSAGE};
use crate::fastforward::fast_forward;
use crate::finish::{Facts, Inputs, commit_of, in_folder};
use crate::finish_end::{Mark, after_commit, commit_first, delete_branch, done, remove_folder, update_record};
use crate::git::{Git, failure, short};
use crate::limits::{Limits, MergeHow};
use crate::paths::clip;
use crate::switch::{MAX_FILES, not_run, refusal};

/// The most conflicted files a refusal's message names; `files` lists up to [`MAX_FILES`].
const NAMED: usize = 10;

/// Merges the worktree of `facts` into its target as `inputs` say. The target the person
/// confirmed (`inputs.target`, the plan's [`crate::finish::TARGET`]) must be the current branch
/// at the same tip: another, or none sent, is `target-moved`.
pub fn merge(git: &mut Git, limits: &Limits, facts: &Facts, inputs: &Inputs) -> Result<Value, Value> {
    let (Some(target), Some(target_tip)) = (facts.target.as_deref(), facts.target_tip.as_deref()) else {
        return Err(refusal("no-target", "the workspace's current branch has no commit to merge into: commit on it first"));
    };
    let Some(tip) = facts.tip.as_deref() else {
        return Err(refusal("gone", format!("the branch {} is gone: End and discard removes what is left of the worktree", facts.branch)));
    };
    let dirty = !facts.dirty().is_empty();
    // Pressed again after the fast-forward worked and the removal did not: the target moved by
    // the merge itself, and only the removal is left. Anything more merges, into what was confirmed.
    if facts.merged() && !dirty && adds_nothing(git, target_tip, tip)? {
        return finish(git, facts, format!("{} was merged into {target} already", facts.branch));
    }
    confirmed_target(facts, inputs.target.as_deref())?;
    if inputs.how != MergeHow::Rebase {
        check_message(&inputs.message)?;
    }
    if dirty && inputs.how != MergeHow::Squash {
        check_message(&inputs.commit_message)?;
    }
    // A squash takes the uncommitted files into its one commit: they are committed on the branch
    // with the same message, and the branch goes.
    let first = if inputs.how == MergeHow::Squash { &inputs.message } else { &inputs.commit_message };
    let committed = commit_first(git, limits, facts, first)?;
    let refused = |answer: Value| after_commit(answer, facts, committed.as_deref());
    let tip = match &committed {
        Some(commit) => commit.clone(),
        None => tip.to_owned(),
    };
    let commit = match inputs.how {
        MergeHow::Rebase => rebase(git, limits, facts, target_tip).map_err(refused)?,
        how => {
            let tree = merge_tree(git, facts, target, target_tip, &tip).map_err(refused)?;
            if tree == tree_of(git, target_tip).map_err(refused)? {
                return Err(refused(nothing(facts, target)));
            }
            let parents: Vec<&str> = if how == MergeHow::Merge { vec![target_tip, &tip] } else { vec![target_tip] };
            commit_tree(git, limits, &tree, &parents, &inputs.message).map_err(refused)?
        }
    };
    if commit == target_tip {
        return Err(refused(nothing(facts, target)));
    }
    fast_forward(git, target, target_tip, &commit).map_err(refused)?;
    let mut warnings = Vec::new();
    update_record(git, facts, Mark::Merged, &mut warnings);
    let how = match inputs.how {
        MergeHow::Squash => format!("squash commit {}", short(&commit)),
        MergeHow::Rebase => format!("rebased, now at {}", short(&commit)),
        MergeHow::Merge => format!("merge commit {}", short(&commit)),
    };
    finish(git, facts, format!("Merged {} into {target} ({how})", facts.branch)).map(|mut answer| {
        if let Some(list) = answer["warnings"].as_array_mut() {
            list.extend(warnings.into_iter().map(Value::from));
        }
        answer
    })
}

/// After the merge: the worktree, the branch and the record go.
fn finish(git: &mut Git, facts: &Facts, merged: String) -> Result<Value, Value> {
    remove_folder(git, facts, false).map_err(|mut refusal| {
        let said = refusal["message"].as_str().unwrap_or_default().to_owned();
        refusal["message"] = json!(format!("{merged}, but {said}"));
        refusal
    })?;
    let mut warnings = Vec::new();
    delete_branch(git, facts, &mut warnings);
    update_record(git, facts, Mark::Removed("merged"), &mut warnings);
    Ok(done(format!("{merged}; the worktree and its branch were removed"), warnings))
}

/// Refuses `target-moved` unless `confirmed` (`<branch> <tip>`) is the current branch at its tip.
fn confirmed_target(facts: &Facts, confirmed: Option<&str>) -> Result<(), Value> {
    let now = facts.target_choice();
    match confirmed {
        Some(confirmed) if now.as_deref() == Some(confirmed) => Ok(()),
        Some(confirmed) => {
            let (branch, tip) = confirmed.split_once(' ').unwrap_or((confirmed, ""));
            let said = if facts.target.as_deref() == Some(branch) {
                format!("the branch {branch} moved since the plan (it was at {}): look at the plan again", short(tip))
            } else {
                format!("the workspace's current branch is now {}, not {}: look at the plan again", facts.target.as_deref().unwrap_or("none"), clip(branch))
            };
            Err(refusal("target-moved", said))
        }
        None => Err(refusal("target-moved", "the merge's target was not confirmed (the plan's Into field): look at the plan again")),
    }
}

fn nothing(facts: &Facts, target: &str) -> Value {
    refusal(
        "nothing-to-merge",
        format!("the branch {target} already has every change of {}: there is nothing to merge (End and discard removes the worktree)", facts.branch),
    )
}

/// A squash or merge commit's message: not empty, no NUL, at most 1 MiB, as `git.commit` takes it.
fn check_message(message: &str) -> Result<(), Value> {
    if message.trim().is_empty() {
        return Err(refusal("empty-message", "the commit message is empty: say what the change does"));
    }
    if message.contains('\0') || message.len() > MAX_MESSAGE {
        return Err(refusal("invalid-message", "the commit message has a NUL character or is over 1 MiB: take the character out, or shorten it"));
    }
    Ok(())
}

fn tree_of(git: &mut Git, commit: &str) -> Result<String, Value> {
    let out = git.ok(&["rev-parse", "--verify", &format!("{commit}^{{tree}}")]).map_err(|m| not_run(git, m))?;
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}

/// Whether merging `tip` into `target_tip` would change nothing.
fn adds_nothing(git: &mut Git, target_tip: &str, tip: &str) -> Result<bool, Value> {
    Ok(match written_merge(git, target_tip, tip)? {
        Ok(tree) => tree == tree_of(git, target_tip)?,
        Err(_) => false,
    })
}

/// `merge-tree --write-tree` of `tip` into `target_tip`, which writes objects only: the merged
/// tree, or the conflicted files.
fn written_merge(git: &mut Git, target_tip: &str, tip: &str) -> Result<Result<String, Vec<String>>, Value> {
    let output = git.run(&["merge-tree", "--write-tree", "--name-only", "--no-messages", target_tip, tip], None).map_err(|m| not_run(git, m))?;
    let text = String::from_utf8_lossy(&output.stdout).replace('\r', "");
    let mut lines = text.lines();
    let tree = lines.next().unwrap_or_default().trim().to_owned();
    match output.exit_code {
        Some(0) if !tree.is_empty() => Ok(Ok(tree)),
        Some(1) => {
            let mut files: Vec<String> = Vec::new();
            for line in lines.take_while(|l| !l.is_empty()) {
                if !files.iter().any(|f| f == line) {
                    files.push(line.to_owned());
                }
            }
            Ok(Err(files))
        }
        _ => Err(refusal("failed", failure("merge-tree", &output))),
    }
}

/// The tree of `tip` merged into `target_tip`; `conflicts` with the files.
fn merge_tree(git: &mut Git, facts: &Facts, target: &str, target_tip: &str, tip: &str) -> Result<String, Value> {
    written_merge(git, target_tip, tip)?.map_err(|files| {
        conflicts(
            files,
            format!("merging {} into {target} would conflict", facts.branch),
            "Nothing was changed: bring the target into the worktree and resolve the conflicts there (git merge in the worktree), then end again",
        )
    })
}

fn conflicts(files: Vec<String>, what: String, then: &str) -> Value {
    let named: Vec<&str> = files.iter().take(NAMED).map(String::as_str).collect();
    let more = files.len().saturating_sub(NAMED);
    let mut list = named.join(", ");
    if more > 0 {
        list.push_str(&format!(" and {more} more"));
    }
    let mut answer = refusal("conflicts", format!("{what} in {list}. {then}"));
    answer["files"] = json!(files.iter().take(MAX_FILES).collect::<Vec<_>>());
    answer
}

/// `commit-tree`: a commit of `tree` with `parents`, made as the person, never signed.
fn commit_tree(git: &mut Git, limits: &Limits, tree: &str, parents: &[&str], message: &str) -> Result<String, Value> {
    let identity = edit::identity(git, limits)?;
    let mut args: Vec<&str> = vec!["-c", "commit.gpgsign=false"];
    args.extend(identity.iter().map(String::as_str));
    args.extend(["commit-tree", tree]);
    for parent in parents {
        args.extend(["-p", parent]);
    }
    let text = format!("{}\n", message.trim());
    let out = git.ok_with(&args, Some(text.as_bytes())).map_err(|m| refusal("failed", m))?;
    Ok(String::from_utf8_lossy(&out).trim().to_owned())
}

/// Rebases the branch onto `onto` in the worktree, as the person; on a conflict the rebase is
/// aborted there, so the worktree is as it was. Its new last commit.
fn rebase(git: &mut Git, limits: &Limits, facts: &Facts, onto: &str) -> Result<String, Value> {
    let Some(folder) = &facts.folder else {
        return Err(refusal("gone", "the worktree's folder is gone, and a rebase runs there: choose a squash or a merge commit"));
    };
    in_folder(git, &folder.cwd, &folder.host, &facts.workspace, |git| {
        let identity = edit::identity(git, limits)?;
        let mut args: Vec<&str> = vec!["-c", "commit.gpgsign=false", "-c", "rebase.autoStash=false", "-c", "rebase.updateRefs=false"];
        args.extend(identity.iter().map(String::as_str));
        args.extend(["rebase", "--quiet", "--no-autosquash", "--end-of-options", onto]);
        let output = git.run(&args, None).map_err(|m| not_run(git, m))?;
        if output.exit_code == Some(0) {
            return commit_of(git, "HEAD")?.ok_or_else(|| refusal("failed", "the rebase left no commit"));
        }
        let unmerged = git.ok(&["diff", "--name-only", "--diff-filter=U", "-z"]).unwrap_or_default();
        let files: Vec<String> = String::from_utf8_lossy(&unmerged).split('\0').filter(|f| !f.is_empty()).map(str::to_owned).collect();
        let aborted = git.run(&["rebase", "--abort"], None);
        let mut then =
            "The rebase was aborted, so the worktree is as it was: resolve them there (git rebase in the worktree), or choose a merge commit".to_owned();
        if !matches!(&aborted, Ok(out) if out.exit_code == Some(0)) {
            then = "The rebase could not be aborted: run git rebase --abort in the worktree".to_owned();
        }
        if files.is_empty() {
            return Err(refusal("failed", format!("{}. {then}", failure("rebase", &output))));
        }
        Err(conflicts(files, format!("rebasing {} onto the target conflicts", facts.branch), &then))
    })
}
