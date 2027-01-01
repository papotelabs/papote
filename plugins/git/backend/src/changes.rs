//! The Changes pane's data (wiki: Git plugin › The tab and the panes): the handler `changes`
//! groups `git status` into Conflicts, Staged, Changes and Untracked, each row with its status
//! letter and, for tracked files, its added and removed lines; `badge` counts the changed files
//! for the pane's rail button. At most `maxStatusFiles` files are listed, after the filter; above
//! it the answer says how many there are. It only reads: the pane's writes are `edit.rs`'s.

use std::collections::HashMap;

use serde_json::{Value, json};

use crate::diff::{FileStat, parse_numstat};
use crate::git::{Git, Repo};
use crate::limits::Limits;
use crate::status::{self, Change, Conflict, Status};

/// One row of a group.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub path: String,
    /// The path before a rename or a copy (staged only).
    pub from: Option<String>,
    /// The status letter shown: `M`, `A`, `D`, `R`, `C`, `T`, `?` untracked, or git's two
    /// letters of a conflict (`UU`).
    pub letter: String,
    pub added: Option<u64>,
    pub removed: Option<u64>,
    pub binary: bool,
    pub submodule: bool,
}

impl Row {
    fn to_json(&self) -> Value {
        let mut row = json!({ "path": self.path, "letter": self.letter });
        if let Some(from) = &self.from {
            row["from"] = json!(from);
        }
        if self.binary {
            row["binary"] = json!(true);
        } else if let (Some(added), Some(removed)) = (self.added, self.removed) {
            row["added"] = json!(added);
            row["removed"] = json!(removed);
        }
        if self.submodule {
            row["submodule"] = json!(true);
        }
        row
    }
}

/// The four groups, in the pane's order.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Groups {
    pub conflicts: Vec<Row>,
    pub staged: Vec<Row>,
    pub unstaged: Vec<Row>,
    pub untracked: Vec<Row>,
    /// Changed files in all (conflicts and changes; a file both staged and not counts once).
    pub files: usize,
    /// Files that match the filter.
    pub matched: usize,
    /// Files listed: `matched`, at most `max`.
    pub listed: usize,
}

/// A numstat by path, so each row finds its counts at once on a large change.
type ByPath<'a> = HashMap<&'a str, &'a FileStat>;

fn by_path(stats: Option<&[FileStat]>) -> Option<ByPath<'_>> {
    stats.map(|stats| stats.iter().map(|s| (s.path.as_str(), s)).collect())
}

fn row(change: &Change, letter: char, stats: Option<&ByPath>) -> Row {
    let stat = stats.and_then(|s| s.get(change.path.as_str()).copied());
    Row {
        path: change.path.clone(),
        from: if letter == 'R' || letter == 'C' { change.from.clone() } else { None },
        letter: letter.to_string(),
        added: stat.and_then(|s| s.added),
        removed: stat.and_then(|s| s.removed),
        binary: stat.is_some_and(FileStat::binary),
        submodule: change.submodule,
    }
}

/// Whether `path` matches the filter: every word of it, without regard to case.
pub fn matches(path: &str, filter: &str) -> bool {
    let path = path.to_lowercase();
    filter.split_whitespace().all(|word| path.contains(&word.to_lowercase()))
}

/// Adds the conflicts that match the filter, up to `max` rows listed.
fn add_conflicts(groups: &mut Groups, conflicts: &[Conflict], filter: &str, max: usize) {
    for conflict in conflicts.iter().filter(|c| matches(&c.path, filter)) {
        groups.matched += 1;
        if groups.listed < max {
            groups.listed += 1;
            groups.conflicts.push(Row {
                path: conflict.path.clone(),
                from: None,
                letter: conflict.code.clone(),
                added: None,
                removed: None,
                binary: false,
                submodule: false,
            });
        }
    }
}

/// Groups a parsed status. `staged` and `unstaged` are the `--numstat` of the index against HEAD
/// and of the working folder against the index (None when they could not be read: no counts).
pub fn group(status: &Status, staged: Option<&[FileStat]>, unstaged: Option<&[FileStat]>, filter: &str, max: usize) -> Groups {
    let mut groups = Groups { files: status.conflicts.len() + status.changes.len(), ..Groups::default() };
    let (staged, unstaged) = (by_path(staged), by_path(unstaged));
    add_conflicts(&mut groups, &status.conflicts, filter, max);
    for change in &status.changes {
        if !matches(&change.path, filter) {
            continue;
        }
        groups.matched += 1;
        if groups.listed >= max {
            continue;
        }
        groups.listed += 1;
        if change.staged == '?' {
            groups.untracked.push(row(change, '?', None));
            continue;
        }
        if change.staged != '.' {
            groups.staged.push(row(change, change.staged, staged.as_ref()));
        }
        if change.unstaged != '.' {
            groups.unstaged.push(row(change, change.unstaged, unstaged.as_ref()));
        }
    }
    groups
}

/// A short hash of what the pane shows, so a view can tell whether a read found something new.
pub fn fingerprint(parts: &[&[u8]]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for part in parts {
        for byte in part.iter().chain(std::iter::once(&0u8)) {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}

/// The `git status` the pane reads: every untracked file (not one row per folder), so each row
/// opens a diff.
pub(crate) fn read_status(git: &mut Git) -> Result<(Vec<u8>, bool), String> {
    let output = git.run(&["status", "--porcelain=v2", "--branch", "-z", "--untracked-files=all"], None)?;
    if output.exit_code != Some(0) {
        return Err(crate::git::failure("status", &output));
    }
    Ok((output.stdout, output.dropped > 0))
}

/// A `--numstat` for the counts; None when it fails or runs out of time: the rows go without.
fn numstat(git: &mut Git, staged: bool) -> Option<Vec<u8>> {
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-color", "-M", "--numstat", "-z"];
    if staged {
        args.push("--cached");
    }
    git.ok(&args).ok()
}

/// The handler `changes { filter? }`; `hasRemote` says whether the repository has a remote.
pub fn changes(git: &mut Git, repo: &Repo, limits: &Limits, filter: &str) -> Result<Value, String> {
    let (raw, cut) = read_status(git)?;
    let parsed = status::parse(&raw);
    let staged_raw = numstat(git, true);
    let unstaged_raw = numstat(git, false);
    let staged = staged_raw.as_deref().map(parse_numstat);
    let unstaged = unstaged_raw.as_deref().map(parse_numstat);
    let groups = group(&parsed, staged.as_deref(), unstaged.as_deref(), filter, limits.max_status_files);
    let rows = |rows: &[Row]| rows.iter().map(Row::to_json).collect::<Vec<_>>();
    let operation = status::operation(git, repo);
    // Whether there is a remote to push to; left out when git could not list them.
    let has_remote = crate::branches::remote_names(git).ok().map(|names| !names.is_empty());
    // What the pane shows that git's status does not print (an operation begun, a remote added)
    // moves the fingerprint too: the other views then read again.
    let shown = format!("{}|{}", operation.unwrap_or_default(), has_remote.map_or("?", |has| if has { "remote" } else { "none" }));
    // The refs and where they point: the History's labels and commits follow a branch moved,
    // made or deleted (an End and merge), which git's status of this folder does not print.
    let refs = git.ok(&["for-each-ref", "--format=%(objectname) %(refname)"]).unwrap_or_default();
    let mut answer = json!({
        "state": "ok",
        "top": repo.top,
        "branch": parsed.branch,
        "head": parsed.oid.as_deref().map(crate::git::short),
        "detached": parsed.branch.is_none() && !repo.unborn,
        "unborn": repo.unborn,
        "upstream": parsed.upstream,
        "ahead": parsed.ahead,
        "behind": parsed.behind,
        "operation": operation,
        "conflicts": rows(&groups.conflicts),
        "staged": rows(&groups.staged),
        "unstaged": rows(&groups.unstaged),
        "untracked": rows(&groups.untracked),
        "files": groups.files,
        "matched": groups.matched,
        "listed": groups.listed,
        "max": limits.max_status_files,
        "truncated": groups.listed < groups.matched,
        "counts": staged.is_some() && unstaged.is_some(),
        "fingerprint": fingerprint(&[&raw, staged_raw.as_deref().unwrap_or_default(), unstaged_raw.as_deref().unwrap_or_default(), shown.as_bytes(), &refs]),
    });
    if cut {
        // git's status was over the runner's 4 MiB: the files past it are not counted.
        answer["more"] = json!(true);
    }
    if let Some(has) = has_remote {
        answer["hasRemote"] = json!(has);
    }
    Ok(answer)
}

/// The handler `badge { pane }`: the number of changed files, none when there are none.
pub fn badge(git: &mut Git) -> Result<Value, String> {
    let (raw, cut) = read_status(git)?;
    let parsed = status::parse(&raw);
    let files = parsed.conflicts.len() + parsed.changes.len();
    if files == 0 {
        return Ok(json!({ "text": "" }));
    }
    let text = if cut { format!("{files}+") } else { files.to_string() };
    Ok(json!({ "text": text, "tone": if parsed.conflicts.is_empty() { "primary" } else { "danger" } }))
}
