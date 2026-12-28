//! A side of a comparison made to mean the same commit in every folder of the repository, for
//! `show.rs`'s `branch` with a `head` named. That address names no folder, so the Review screen
//! resolves both sides in whatever folder the person looks at, while the card counted them in the
//! folder the tool was asked about. A branch, a tag and a remote-tracking branch are shared by
//! every worktree, and stay as they were named. `HEAD` is each worktree's own, and so are
//! `ORIG_HEAD`, `FETCH_HEAD` and the like: `HEAD` becomes the branch checked out there (its commit
//! when it is on none), any other name the full hash it names there.

use crate::compare;
use crate::git::Git;
use crate::worktree;

/// The refs every worktree shares, which a comparison resolves the same in any of them.
const SHARED: [&str; 3] = ["refs/heads/", "refs/tags/", "refs/remotes/"];

/// Whether `name`, which `compare::resolve` finds, is a branch, a tag or a remote-tracking branch.
fn shared(git: &mut Git, name: &str) -> Result<bool, String> {
    // A branch comes first, as `compare::resolve` takes it.
    if !name.starts_with("refs/") && compare::verify(git, &format!("refs/heads/{name}"))?.is_some() {
        return Ok(true);
    }
    // The ref git reads the name as: none for a hash cut short, the name itself for a worktree's own (`ORIG_HEAD`).
    let out = git.run(&["rev-parse", "--symbolic-full-name", "--verify", "--quiet", "--end-of-options", name], None)?;
    if out.exit_code != Some(0) {
        // Git itself knows no such name: `compare::resolve` found the one remote's branch of that name.
        return Ok(true);
    }
    let full = String::from_utf8_lossy(&out.stdout);
    Ok(SHARED.iter().any(|prefix| full.trim().starts_with(prefix)))
}

/// `name`, a side the repository has in the folder `git` runs in, as a name that means the same
/// commit in any folder: see the module's text.
pub(crate) fn pinned(git: &mut Git, name: &str) -> Result<String, String> {
    if compare::commit_id(name).is_ok() {
        return Ok(name.to_owned());
    }
    if name == "HEAD" {
        let branch = worktree::current_branch(git).map_err(|failure| failure.message)?;
        // Not a branch whose name a comparison would read as something else (`HEAD`, a hash, a full ref).
        if let Some(branch) = branch.filter(|b| b != "HEAD" && !b.starts_with("refs/") && compare::commit_id(b).is_err()) {
            return Ok(branch);
        }
    } else if shared(git, name)? {
        return Ok(name.to_owned());
    }
    match compare::resolve(git, name)? {
        Some(found) => Ok(found.commit),
        None => Err(format!("{name} is not a commit of this repository: check the name (git.status lists the branches)")),
    }
}
