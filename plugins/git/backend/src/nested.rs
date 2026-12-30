//! The writes beside repositories nested in the workspace's: gitlinks in its index, submodules
//! listed in `.gitmodules` or not. To tell whether such a folder holds edits not committed, git
//! starts a second git there, which runs the filters the nested repository's own config names:
//! `hardening.rs` reads the top repository's config only, and that git is not given its options.
//! - **stage**: `git add` does that for every gitlink of the index its pathspecs cover, and has no
//!   option to skip it. So when the targets cover a gitlink, the changed paths under them are read
//!   from the hardened `status` (which leaves those edits out) and split by what the index holds
//!   and what the working folder still has (`Changed`), so that no `git add` pathspec is, or
//!   lies above, a gitlink of the index:
//!   - `git add`, first: untracked paths, and the paths whose index entry is no gitlink, changed or
//!     gone (a file that became a nested repository included: git records its commit and starts no
//!     git there). A path it refuses as not found leaves nothing staged.
//!   - `git update-index --force-remove`, which never looks at the working folder: gitlinks gone,
//!     and files gone beyond a folder made a symlink, where `git add` refuses to look.
//!   - `git update-index --add --remove`, last: gitlinks of the index still there, recorded at
//!     their commit (or as the file or symlink that replaced them) without starting a git there,
//!     and an untracked file or symlink that replaced a folder holding a gitlink, once that gitlink
//!     is out of the index.
//!
//!   When a later run fails, the answer says what the earlier ones staged. Targets that cover no
//!   gitlink go to `git add` as given, so a path that is not there or is ignored is refused as
//!   before, and a repository with no gitlink stages as it always did. The differences with plain
//!   `git add --all` are tested in `tests/nested_stage_tests.rs`.
//! - **commit**: git refuses an amend that would leave an empty commit after printing a status of
//!   the working folder, so that amend is refused before git runs ([`empty_amend`]).
//! - **switch** runs `--quiet` (`switch.rs`): git would else list the changes it carries along.

use std::collections::HashMap;

use serde_json::Value;

use crate::edit::{Targets, pathspec, run};
use crate::git::Git;
use crate::paths::clip;
use crate::switch::{exists, not_run, refusal};

/// A gitlink's mode, in `ls-files --stage` and `status --porcelain=v2`.
const GITLINK: &[u8] = b"160000";
/// The working folder's mode in `status --porcelain=v2` of a path no longer there.
const GONE: &[u8] = b"000000";
/// What `git add` says of paths outside a sparse checkout, which it leaves as they are.
const OUTSIDE_SPARSE: &str = "outside of your sparse-checkout definition";
/// Above this many bytes of paths, the index is listed whole rather than for the paths given.
const NARROW_MAX: usize = 16 * 1024;

/// Repository paths as git prints them, bytes kept as they are.
type Paths = Vec<Vec<u8>>;

/// `target` as git reads it: `.` and empty segments gone; empty for the whole repository.
fn normal(target: &str) -> String {
    target.split('/').filter(|s| !s.is_empty() && *s != ".").collect::<Vec<_>>().join("/")
}

/// Whether `path` is the normal target `target` or lies under it (either may be `dir/`, as an
/// untracked folder is listed).
fn under(path: &[u8], target: &[u8]) -> bool {
    let (path, target) = (path.strip_suffix(b"/").unwrap_or(path), target.strip_suffix(b"/").unwrap_or(target));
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

/// The changed paths under the targets, by the run that stages each.
#[derive(Default)]
struct Changed {
    /// For `git add`: the untracked paths, and the paths whose index entry is no gitlink, changed or
    /// gone: it replaces a file by the folder that took its name in one run, refuses a folder that
    /// is a repository with no commit, and leaves what is outside a sparse checkout, as plain git
    /// does.
    add: Paths,
    /// Gitlinks gone from the working folder, and the files gone whose folder became a symlink,
    /// which `git add` refuses to look beyond: `update-index --force-remove`.
    gone: Paths,
    /// Still there where the index holds a gitlink (at any stage), and the untracked paths above a
    /// gitlink gone (a folder that held one made a file): `update-index --add --remove`.
    record: Paths,
}

/// Whether a folder above `path` is now a symlink; `seen` keeps the answer of each folder looked
/// at. A name that is not UTF-8 cannot be looked up, and is taken as none, so that `git add`
/// decides.
fn beyond_link(git: &mut Git, path: &[u8], seen: &mut HashMap<String, bool>) -> bool {
    let Ok(path) = std::str::from_utf8(path) else { return false };
    path.match_indices('/').any(|(end, _)| {
        let folder = &path[..end];
        if let Some(link) = seen.get(folder) {
            return *link;
        }
        let link = git.host().is_link(&format!("{}/{folder}", git.cwd.trim_end_matches('/')));
        seen.insert(folder.to_owned(), link);
        link
    })
}

/// The paths under the normal targets `wide` that differ in the working folder, from the hardened
/// `status`, split as [`Changed`] says.
fn changed_under(git: &mut Git, wide: &[String]) -> Result<Changed, Value> {
    let output = run(git, &["status", "--porcelain=v2", "-z", "--no-renames", "--untracked-files=normal"], None)?;
    if output.dropped > 0 {
        return Err(refusal(
            "failed",
            "the list of changed files is longer than Git reads at once, and staging beside a repository nested in this one needs it whole: nothing was staged. Stage from a terminal, or commit or ignore some of the changes first",
        ));
    }
    let mut changed = Changed::default();
    let (mut untracked, mut gone_files, mut gone_links) = (Vec::new(), Vec::new(), Vec::new());
    let mut entries = output.stdout.split(|b| *b == 0);
    while let Some(entry) = entries.next() {
        // How many fields an entry has, the path last, which of them are the index's modes (each
        // stage of a conflict) and which is the working folder's.
        let (fields, index, work) = match entry.first() {
            Some(b'1') => (9, 4..5, 5),
            Some(b'2') => {
                entries.next(); // the original path
                (10, 4..5, 5)
            }
            Some(b'u') => (11, 3..6, 6),
            Some(b'?') => (2, 0..0, 0),
            _ => continue,
        };
        let parts: Vec<&[u8]> = entry.splitn(fields, |b| *b == b' ').collect();
        let Some(path) = parts.get(fields - 1).filter(|_| parts.len() == fields) else { continue };
        // A change only staged already has nothing for `add` to do.
        let staged_only = matches!(entry[0], b'1' | b'2') && parts[1].get(1) == Some(&b'.');
        if staged_only || !wide.iter().any(|t| under(path, t.as_bytes())) {
            continue;
        }
        let path = path.to_vec();
        let link = parts[index].contains(&GITLINK);
        match (entry[0] == b'?', parts[work] == GONE, link) {
            (true, ..) => untracked.push(path),
            (false, true, true) => gone_links.push(path),
            (false, true, false) => gone_files.push(path),
            (false, false, true) => changed.record.push(path),
            (false, false, false) => changed.add.push(path),
        }
    }
    let mut links = HashMap::new();
    for path in gone_files {
        let to = if beyond_link(git, &path, &mut links) { &mut changed.gone } else { &mut changed.add };
        to.push(path);
    }
    for path in untracked {
        let above = gone_links.iter().any(|link| under(link, &path));
        (if above { &mut changed.record } else { &mut changed.add }).push(path);
    }
    changed.gone.extend(gone_links);
    Ok(changed)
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
    let covers = |target: &str| links.as_ref().is_none_or(|links| links.iter().any(|link| under(link, normal(target).as_bytes())));
    let (wide, plain): (Vec<&String>, Vec<&String>) = targets.paths.iter().partition(|t| covers(t));
    let wide: Vec<String> = if targets.all {
        if links.as_ref().is_some_and(Vec::is_empty) { Vec::new() } else { vec![String::new()] }
    } else {
        wide.iter().map(|t| normal(t)).collect()
    };
    if wide.is_empty() {
        return Ok(false);
    }
    let changed = changed_under(git, &wide)?;
    let plain: Vec<String> = plain.into_iter().cloned().collect();
    let mut add = pathspec(&plain);
    // Every run reads pathspecs literally (`git.rs`): a path named like a pattern is that path.
    add.extend(nul_list(&changed.add));
    // `add` first: a path it refuses as not found leaves nothing staged. It stages the other paths
    // when it refuses an ignored one, or one outside a sparse checkout: the runs after it go on.
    let mut refused = None;
    if !add.is_empty()
        && let Err(answer) = run(git, &["add", "--pathspec-from-file=-", "--pathspec-file-nul"], Some(&add))
    {
        let sparse = answer["message"].as_str().is_some_and(|m| m.contains(OUTSIDE_SPARSE));
        if answer["reason"] != "ignored" && !sparse {
            return Err(answer);
        }
        // `git add --all` leaves what is outside a sparse checkout alone and says nothing; only a
        // path given by name is refused.
        refused = (!sparse || !plain.is_empty()).then_some(answer);
    }
    // Removals before the records: a file that replaced a folder holding a gitlink is recorded once
    // that gitlink is out of the index.
    let steps: [(&[&str], &Paths); 2] =
        [(&["update-index", "-z", "--force-remove", "--stdin"], &changed.gone), (&["update-index", "-z", "--add", "--remove", "--stdin"], &changed.record)];
    let mut staged = !add.is_empty();
    for (step, (args, paths)) in steps.iter().enumerate() {
        if paths.is_empty() {
            continue;
        }
        if let Err(mut answer) = run(git, args, Some(&nul_list(paths))) {
            if staged {
                let names: Vec<String> = steps[step..].iter().flat_map(|(_, p)| p.iter()).map(|p| String::from_utf8_lossy(p).into_owned()).collect();
                let message = answer["message"].as_str().unwrap_or_default().to_owned();
                answer["message"] = format!("{message}. The other changes were staged, but not those of {}", clip(&names.join(", "))).into();
            }
            return Err(answer);
        }
        staged = true;
    }
    refused.map_or(Ok(true), Err)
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
