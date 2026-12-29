//! The writes beside repositories nested in the workspace's: gitlinks in its index, submodules
//! listed in `.gitmodules` or not. To tell whether such a folder holds edits not committed, git
//! starts a second git there, which runs the filters the nested repository's own config names:
//! `hardening.rs` reads the top repository's config only, and that git is not given its options.
//! - **stage**: `git add` does that for every gitlink its pathspecs cover, and has no option to
//!   skip it. So when the targets cover a gitlink, the changed paths under them are read from the
//!   hardened `status` (which leaves those edits out) and split: the other paths go to `git add`,
//!   the changed gitlinks to `git update-index`, which records a nested repository's commit
//!   without starting a git there. Targets that cover none go to `git add` as given, so a path that
//!   is not there or is ignored is refused as before, and a repository with no gitlink stages as
//!   it always did.
//! - **commit**: git refuses an amend that would leave an empty commit after printing a status of
//!   the working folder, so that amend is refused before git runs ([`empty_amend`]).
//! - **switch** runs `--quiet` (`switch.rs`): git would else list the changes it carries along.

use serde_json::Value;

use crate::edit::{Targets, pathspec, run};
use crate::git::Git;
use crate::paths::clip;
use crate::switch::{exists, not_run, refusal};

/// A gitlink's mode, in `ls-files --stage` and `status --porcelain=v2`.
const GITLINK: &[u8] = b"160000";
/// Above this many bytes of paths, the index is listed whole rather than for the paths given.
const NARROW_MAX: usize = 16 * 1024;

/// Repository paths as git prints them, bytes kept as they are.
type Paths = Vec<Vec<u8>>;

/// `target` as git reads it: `.` and empty segments gone; empty for the whole repository.
fn normal(target: &str) -> String {
    target.split('/').filter(|s| !s.is_empty() && *s != ".").collect::<Vec<_>>().join("/")
}

/// Whether `path` (`dir/` for an untracked folder) is the normal target `target` or lies under it.
fn under(path: &[u8], target: &str) -> bool {
    let (path, target) = (path.strip_suffix(b"/").unwrap_or(path), target.as_bytes());
    target.is_empty() || path == target || (path.starts_with(target) && path.get(target.len()) == Some(&b'/'))
}

/// The index's gitlinks (any stage) the targets may cover; None when the listing was cut at the
/// runner's cap, so some may be missing.
fn gitlinks(git: &mut Git, targets: &Targets) -> Result<Option<Paths>, Value> {
    let mut args = vec!["ls-files", "--stage", "-z"];
    let size: usize = targets.paths.iter().map(|p| p.len() + 1).sum();
    if !targets.all && size <= NARROW_MAX && targets.paths.iter().all(|t| !normal(t).is_empty()) {
        args.push("--");
        args.extend(targets.paths.iter().map(String::as_str));
    }
    let output = run(git, &args, None)?;
    if output.dropped > 0 {
        return Ok(None);
    }
    let mut links: Paths = output
        .stdout
        .split(|b| *b == 0)
        .filter_map(|entry| {
            let tab = entry.iter().position(|b| *b == b'\t')?;
            (entry.starts_with(GITLINK) && entry.get(GITLINK.len()) == Some(&b' ')).then(|| entry[tab + 1..].to_vec())
        })
        .collect();
    links.dedup();
    Ok(Some(links))
}

/// The paths under the normal targets `wide` that differ in the working folder, from the hardened
/// `status`: the others, and the gitlinks (a gitlink's mode on any side).
fn changed_under(git: &mut Git, wide: &[String]) -> Result<(Paths, Paths), Value> {
    let output = run(git, &["status", "--porcelain=v2", "-z", "--no-renames", "--untracked-files=normal"], None)?;
    if output.dropped > 0 {
        return Err(refusal(
            "failed",
            "the list of changed files is longer than Git reads at once, and staging beside a repository nested in this one needs it whole: nothing was staged. Stage from a terminal, or commit or ignore some of the changes first",
        ));
    }
    let (mut files, mut links) = (Vec::new(), Vec::new());
    let mut entries = output.stdout.split(|b| *b == 0);
    while let Some(entry) = entries.next() {
        // How many fields an entry has, the path last, and which of them are modes.
        let (fields, modes) = match entry.first() {
            Some(b'1') => (9, 3..6),
            Some(b'2') => {
                entries.next(); // the original path
                (10, 3..6)
            }
            Some(b'u') => (11, 3..7),
            Some(b'?') => (2, 0..0),
            _ => continue,
        };
        let parts: Vec<&[u8]> = entry.splitn(fields, |b| *b == b' ').collect();
        let Some(path) = parts.get(fields - 1).filter(|_| parts.len() == fields) else { continue };
        // A change only staged already has nothing for `add` to do.
        let staged_only = matches!(entry[0], b'1' | b'2') && parts[1].get(1) == Some(&b'.');
        if staged_only || !wide.iter().any(|t| under(path, t)) {
            continue;
        }
        let link = parts[modes].contains(&GITLINK);
        (if link { &mut links } else { &mut files }).push(path.to_vec());
    }
    Ok((files, links))
}

/// The paths as `-z` input: each followed by a NUL.
fn nul_list(paths: &[Vec<u8>]) -> Vec<u8> {
    paths.iter().flat_map(|p| p.iter().copied().chain(std::iter::once(0))).collect()
}

/// Stages the targets beside the gitlinks they cover: Ok(true) when it did, Ok(false) when they
/// cover none and the caller runs `git add` as it always did. When the gitlinks' list is cut,
/// every target is taken as covering one: a path that is not there then stages nothing rather
/// than being refused.
pub fn stage(git: &mut Git, targets: &Targets) -> Result<bool, Value> {
    let links = gitlinks(git, targets)?;
    let covers = |target: &str| links.as_ref().is_none_or(|links| links.iter().any(|link| under(link, &normal(target))));
    let (wide, plain): (Vec<&String>, Vec<&String>) = targets.paths.iter().partition(|t| covers(t));
    let wide: Vec<String> = if targets.all {
        if links.as_ref().is_some_and(Vec::is_empty) { Vec::new() } else { vec![String::new()] }
    } else {
        wide.iter().map(|t| normal(t)).collect()
    };
    if wide.is_empty() {
        return Ok(false);
    }
    let (files, changed) = changed_under(git, &wide)?;
    let plain: Vec<String> = plain.into_iter().cloned().collect();
    let mut add = pathspec(&plain);
    add.extend(nul_list(&files));
    // git stages the other paths when it refuses an ignored one: the gitlinks are recorded too.
    let mut ignored = None;
    if !add.is_empty()
        && let Err(answer) = run(git, &["add", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(&add))
    {
        if answer["reason"] != "ignored" {
            return Err(answer);
        }
        ignored = Some(answer);
    }
    if !changed.is_empty()
        && let Err(mut answer) = run(git, &["update-index", "-z", "--add", "--remove", "--stdin"], Some(&nul_list(&changed)))
    {
        if !add.is_empty() {
            let names: Vec<String> = changed.iter().map(|p| String::from_utf8_lossy(p).into_owned()).collect();
            let message = answer["message"].as_str().unwrap_or_default().to_owned();
            answer["message"] = format!("{message}. The other changes were staged, but not the commits of {}", clip(&names.join(", "))).into();
        }
        return Err(answer);
    }
    ignored.map_or(Ok(true), Err)
}

/// Whether amending would leave the last commit empty, which git refuses: what is staged is the
/// tree of HEAD's parent (for a root commit, nothing is staged) and HEAD is no merge. git checks
/// that the same way, with intent-to-add entries left out.
pub fn empty_amend(git: &mut Git) -> Result<bool, Value> {
    if exists(git, "HEAD^2")? {
        return Ok(false);
    }
    let base = if exists(git, "HEAD^1")? {
        "HEAD^1".to_owned()
    } else {
        let tree = run(git, &["hash-object", "-t", "tree", "--stdin"], Some(b""))?;
        String::from_utf8_lossy(&tree.stdout).trim().to_owned()
    };
    let output = git.run(&["diff-index", "--cached", "--quiet", "--ita-invisible-in-index", &base, "--"], None).map_err(|m| not_run(git, m))?;
    match output.exit_code {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(refusal("failed", crate::git::failure("diff-index", &output))),
    }
}
