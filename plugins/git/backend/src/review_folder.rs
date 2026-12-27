//! The working-folder side of a review (`review.rs`): a folder source, or a branches source that
//! includes the uncommitted changes. The files are listed and diffed against the merge base, the
//! working tree included (staged, unstaged, untracked).

use serde_json::{Value, json};

use crate::compare;
use crate::diff::parse_numstat;
use crate::git::Git;
use crate::limits::{Limits, Whitespace};
use crate::review::Target;

/// The working folder's files against the merge base: the files git diffs, then the untracked ones.
/// `keep` is a file the list keeps past the limit (`compare::capped`); `more` says that one of
/// git's three lists was cut (`compare::listing`), so that there are files it does not name.
/// `uncounted` is how many untracked files have their lines in no total: larger than
/// `max_diff_bytes`, which is the most read to count them, or not readable. `added` is then a
/// minimum. A binary file has no lines to count and is not one of them.
pub(crate) fn folder_list(git: &mut Git, limits: &Limits, t: &Target, keep: Option<&str>) -> Result<Value, String> {
    let mut names = compare::diff_base(Whitespace::All);
    names.extend(["--name-status", "-z", &t.merge_base, "--"]);
    let (names, names_cut) = compare::listing(git, &names)?;
    let mut stats = compare::diff_base(Whitespace::All);
    stats.extend(["--numstat", "-z", &t.merge_base, "--"]);
    let (stats, stats_cut) = compare::listing(git, &stats)?;
    let counted = parse_numstat(&stats);
    let mut rows = compare::rows(&compare::parse_name_status(&names), &counted);
    let mut added: u64 = counted.iter().filter_map(|f| f.added).sum();
    let removed: u64 = counted.iter().filter_map(|f| f.removed).sum();
    let (untracked, untracked_cut) = compare::listing(git, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    let cwd = git.cwd.clone();
    let mut uncounted: u64 = 0;
    for path in String::from_utf8_lossy(&untracked).split('\0').filter(|p| !p.is_empty()) {
        let file = format!("{cwd}/{path}");
        let small = git.host().file_size(&file).is_some_and(|size| size <= limits.max_diff_bytes as u64);
        // Above the size read, or not readable: its lines are in no total, which `uncounted` says.
        let bytes = if small { git.host().read(&file) } else { None };
        uncounted += u64::from(bytes.is_none());
        let binary = bytes.as_deref().is_some_and(|read| read.contains(&0));
        let lines = bytes.as_deref().filter(|_| !binary).map_or(0, count_lines);
        added += lines;
        let mut row = json!({ "path": path, "letter": "A", "untracked": true, "added": lines, "removed": 0 });
        if binary {
            row["binary"] = json!(true);
        }
        rows.push(row);
    }
    let total = rows.len();
    let rows = compare::capped(rows, limits.max_status_files, keep);
    // The commit the base was resolved to (`review::target`), never its name read again.
    let (listed, base) = (rows.len(), &t.base);
    Ok(json!({
        "state": "ok",
        "base": { "ref": t.base_name, "commit": base, "short": base.get(..7).unwrap_or(base) },
        "head": { "ref": "worktree" },
        "mergeBase": t.merge_base,
        "files": rows,
        "total": total,
        "listed": listed,
        "max": limits.max_status_files,
        "truncated": listed < total,
        "more": names_cut || stats_cut || untracked_cut,
        "added": added,
        "removed": removed,
        "uncounted": uncounted,
    }))
}

fn count_lines(bytes: &[u8]) -> u64 {
    let newlines = bytes.iter().filter(|b| **b == b'\n').count();
    let open = usize::from(!bytes.is_empty() && !bytes.ends_with(b"\n"));
    u64::try_from(newlines + open).unwrap_or(u64::MAX)
}

/// The working folder's file against the merge base, shaped as `compare.file` answers: side `a` is
/// the merge base's (read as `ref: "commit"`), side `b` the working file (`ref: "worktree"`).
pub(crate) fn folder_file(git: &mut Git, limits: &Limits, t: &Target, path: &str, from: Option<&str>, whitespace: Whitespace) -> Result<Value, String> {
    let a_path = from.unwrap_or(path);
    compare::one_line(a_path)?;
    compare::one_line(path)?;
    let sized = git.run(&["cat-file", "-s", &format!("{}:{a_path}", t.merge_base)], None)?;
    let a_size = if sized.exit_code == Some(0) { String::from_utf8_lossy(&sized.stdout).trim().parse::<u64>().ok() } else { None };
    let file = format!("{}/{path}", git.cwd);
    let b_size = git.host().file_size(&file);
    let mut stat = compare::diff_base(whitespace);
    stat.extend(["--numstat", "-z", &t.merge_base, "--"]);
    if a_path != path {
        stat.push(a_path);
    }
    stat.push(path);
    let stat = parse_numstat(&git.ok(&stat)?).into_iter().find(|s| s.path == path);
    let (mut added, mut removed, mut binary) = (0, 0, false);
    match &stat {
        Some(s) => (added, removed, binary) = (s.added.unwrap_or(0), s.removed.unwrap_or(0), s.binary()),
        None if a_size.is_none() && b_size.is_some_and(|size| size <= limits.max_diff_bytes as u64) => {
            let bytes = git.host().read(&file).unwrap_or_default();
            binary = bytes.contains(&0);
            added = if binary { 0 } else { count_lines(&bytes) };
        }
        None => {}
    }
    let a = match a_size {
        Some(size) => json!({ "ref": "commit", "commit": t.merge_base, "path": a_path, "size": size }),
        None => json!({ "ref": "empty", "path": a_path, "size": 0 }),
    };
    let b = match b_size {
        Some(size) => json!({ "ref": "worktree", "path": path, "size": size }),
        None => json!({ "ref": "empty", "path": path, "size": 0 }),
    };
    let mut answer = json!({
        "path": path,
        "base": t.merge_base,
        "head": null,
        "a": a,
        "b": b,
        "added": added,
        "removed": removed,
        "binary": binary,
        "submodule": false,
        "tooLarge": a_size.unwrap_or(0).max(b_size.unwrap_or(0)) > limits.max_diff_bytes as u64,
        "maxDiffKB": limits.max_diff_bytes / 1024,
        "whitespace": whitespace.name(),
        "noChange": false,
    });
    if let Some(from) = from {
        answer["from"] = json!(from);
    }
    Ok(answer)
}
