//! What binds a discard to what the end dialog showed (`finish.rs`): the plan hands the dialog a
//! fingerprint of the worktree (its branch's tip, its uncommitted files with their status and
//! their content, how many ignored files go with it) as the `state` field, the dialog sends it
//! back unchanged, and `end` reads the worktree again and refuses `changed` when it differs:
//! work written after the dialog was drawn is never thrown away unseen.

use std::hash::{DefaultHasher, Hash, Hasher};

use serde_json::{Value, json};

use crate::finish::{Facts, ignored, in_folder};
use crate::git::Git;
use crate::switch::{not_run, refusal};

/// The id of the plan's field that carries the fingerprint: one choice, sent back unchanged.
pub const STATE: &str = "state";

/// Files over this size count by their size and date only, not their content.
const CONTENT_MAX: u64 = 8 * 1024 * 1024;

/// Whether the worktree has anything the fingerprint binds: a folder, a branch or a stray folder.
pub fn binds(facts: &Facts) -> bool {
    facts.folder.is_some() || facts.tip.is_some() || facts.stray
}

/// The fingerprint of the worktree of `facts` as it is now.
pub fn fingerprint(git: &mut Git, facts: &Facts) -> Result<String, Value> {
    let mut hasher = DefaultHasher::new();
    facts.tip.hash(&mut hasher);
    facts.stray.hash(&mut hasher);
    ignored(git, facts)?.1.hash(&mut hasher);
    if let Some(folder) = &facts.folder {
        let (cwd, host) = (folder.cwd.clone(), folder.host.clone());
        let status = in_folder(git, &cwd, &host, &facts.workspace, |git| {
            let raw = git.ok(&["status", "--porcelain=v2", "-z", "--untracked-files=all"]).map_err(|m| not_run(git, m))?;
            let mut paths: Vec<&String> = folder.dirty.iter().collect();
            paths.sort();
            let mut files = Vec::new();
            for path in paths {
                let file = format!("{cwd}/{path}");
                let size = git.host().file_size(&file);
                let seen = match size {
                    Some(size) if size <= CONTENT_MAX => git.host().read(&file).map(|bytes| {
                        let mut inner = DefaultHasher::new();
                        bytes.hash(&mut inner);
                        inner.finish()
                    }),
                    Some(_) => git.host().modified(&file),
                    None => None,
                };
                files.push((path.clone(), size, seen));
            }
            Ok::<_, Value>((raw, files))
        })?;
        status.hash(&mut hasher);
    }
    Ok(format!("{:016x}", hasher.finish()))
}

/// The plan's field for a discard: the fingerprint as its one choice.
pub fn field(git: &mut Git, facts: &Facts) -> Result<Option<Value>, Value> {
    if !binds(facts) {
        return Ok(None);
    }
    let value = fingerprint(git, facts)?;
    Ok(Some(json!({ "id": STATE, "title": "Worktree as shown", "kind": "choice", "value": value, "choices": [{ "id": value, "title": "as listed above" }] })))
}

/// Refuses `changed` unless `confirmed` is the fingerprint of the worktree now.
pub fn check(git: &mut Git, facts: &Facts, confirmed: Option<&str>) -> Result<(), Value> {
    if !binds(facts) {
        return Ok(());
    }
    if let Some(seen) = confirmed
        && seen == fingerprint(git, facts)?
    {
        return Ok(());
    }
    Err(refusal("changed", "the worktree changed since the dialog (or the dialog did not name its state): open it again and look at what is lost"))
}
