//! What the end actions read of a worktree besides its [`Facts`] (`finish.rs`): the commits of a
//! range, what a discard loses (commits no other ref holds, ignored files, edits git status cannot
//! see) and how far the branch is ahead of the target. Read-only.

use serde_json::Value;

use crate::finish::{Facts, SHOWN, in_folder};
use crate::git::Git;
use crate::switch::not_run;

/// The first [`SHOWN`] of `items`, and how many there are.
pub fn listed(items: &[String]) -> (Vec<String>, usize) {
    (items.iter().take(SHOWN).cloned().collect(), items.len())
}

/// How many commits `range` (rev-list arguments) holds.
pub fn count(git: &mut Git, range: &[&str]) -> Result<usize, Value> {
    let mut args = vec!["rev-list", "--count"];
    args.extend(range);
    let total = git.ok(&args).map_err(|m| not_run(git, m))?;
    Ok(String::from_utf8_lossy(&total).trim().parse().unwrap_or(0))
}

/// The commits of `range` (rev-list arguments), newest first, as `<short hash> <subject>`: the
/// first [`SHOWN`] and how many there are.
pub fn subjects(git: &mut Git, range: &[&str]) -> Result<(Vec<String>, usize), Value> {
    let total = count(git, range)?;
    if total == 0 {
        return Ok((Vec::new(), 0));
    }
    let shown = SHOWN.to_string();
    let mut log = vec!["log", "--format=%h %s", "-n", &shown];
    log.extend(range);
    let out = git.ok(&log).map_err(|m| not_run(git, m))?;
    Ok((String::from_utf8_lossy(&out).lines().map(str::to_owned).collect(), total))
}

/// The subjects of the oldest [`SHOWN`] commits of `range`, oldest first, and how many commits
/// the range holds: a pull request's title is its first commit's subject.
pub fn oldest_subjects(git: &mut Git, range: &[&str]) -> Result<(Vec<String>, usize), Value> {
    let total = count(git, range)?;
    if total == 0 {
        return Ok((Vec::new(), 0));
    }
    let skip = format!("--skip={}", total.saturating_sub(SHOWN));
    let mut log = vec!["log", "--format=%s", &skip];
    log.extend(range);
    let out = git.ok(&log).map_err(|m| not_run(git, m))?;
    let mut lines: Vec<String> = String::from_utf8_lossy(&out).lines().map(str::to_owned).collect();
    lines.reverse();
    Ok((lines, total))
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
    count(git, &[&format!("{target}..{tip}")])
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
