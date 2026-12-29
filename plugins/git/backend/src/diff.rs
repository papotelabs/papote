//! `git.diff` (wiki: Git plugin › `git.diff`): one file or the whole change, against HEAD or the
//! index, with a whitespace option; `binary`, `truncated` and `whitespaceOnly` said. Untracked
//! files are listed with the whole change and diffed alone against nothing.

use serde_json::{Value, json};

use crate::git::{Git, Repo};
use crate::limits::{Limits, Whitespace};

/// A file of a `--numstat` list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileStat {
    pub path: String,
    /// The path before a rename.
    pub from: Option<String>,
    /// None for a binary file (git prints `-`).
    pub added: Option<u64>,
    pub removed: Option<u64>,
}

impl FileStat {
    pub fn binary(&self) -> bool {
        self.added.is_none()
    }

    pub fn to_json(&self) -> Value {
        let mut row = json!({ "path": self.path, "added": self.added, "removed": self.removed, "binary": self.binary() });
        if let Some(from) = &self.from {
            row["from"] = json!(from);
        }
        row
    }
}

/// Parses `--numstat -z`: `added TAB removed TAB path NUL`, or for a rename
/// `added TAB removed TAB NUL from NUL to NUL`.
pub fn parse_numstat(output: &[u8]) -> Vec<FileStat> {
    let text = String::from_utf8_lossy(output);
    let mut parts = text.split('\0');
    let mut files = Vec::new();
    while let Some(entry) = parts.next() {
        let entry = entry.trim_start_matches(['\n', '\r']);
        let mut fields = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (fields.next(), fields.next(), fields.next()) else {
            continue;
        };
        let (from, path) = if path.is_empty() {
            let from = parts.next().unwrap_or_default().to_owned();
            (Some(from), parts.next().unwrap_or_default().to_owned())
        } else {
            (None, path.to_owned())
        };
        // No path: the record a cut list (`compare::listing`) ends in.
        if path.is_empty() {
            continue;
        }
        files.push(FileStat { path, from, added: added.parse().ok(), removed: removed.parse().ok() });
    }
    files
}

/// The patch cut at `max` bytes, at the end of a line; and whether it was cut (by this or by the
/// runner's cap, `dropped`).
pub fn cut_patch(patch: &[u8], dropped: u64, max: usize) -> (String, bool) {
    if patch.len() <= max && dropped == 0 {
        return (String::from_utf8_lossy(patch).into_owned(), false);
    }
    let head = &patch[..patch.len().min(max)];
    let end = head.iter().rposition(|b| *b == b'\n').map_or(head.len(), |n| n + 1);
    (String::from_utf8_lossy(&head[..end]).into_owned(), true)
}

pub fn cut_hint(limits: &Limits) -> String {
    format!(
        "the patch is cut at {} KB (the setting Largest diff the agent gets, maxAgentDiffKB): ask for one path at a time",
        limits.max_agent_diff_bytes / 1024
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Against {
    Head,
    Staged,
    Base,
}

impl Against {
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "head" => Some(Self::Head),
            "staged" => Some(Self::Staged),
            "base" => Some(Self::Base),
            _ => None,
        }
    }
}

pub struct DiffArgs {
    pub path: Option<String>,
    pub against: Against,
    pub whitespace: Whitespace,
}

/// What `git diff` compares to: HEAD (or the empty tree before the first commit) against the
/// working folder, or the index against HEAD.
fn target(git: &mut Git, repo: &Repo, against: Against) -> Result<Vec<String>, String> {
    match against {
        Against::Staged => Ok(vec!["--cached".to_owned()]),
        Against::Head if repo.unborn => {
            let tree = git.ok_with(&["hash-object", "-t", "tree", "--stdin"], Some(b""))?;
            Ok(vec![String::from_utf8_lossy(&tree).trim().to_owned()])
        }
        Against::Head => Ok(vec!["HEAD".to_owned()]),
        Against::Base => {
            Err("against base compares with the branch a conversation's worktree started from; worktrees are not in this version of Git: use head or staged"
                .to_owned())
        }
    }
}

/// `git diff` with the options every diff takes, then `rest`.
fn diff_args<'a>(whitespace: Whitespace, rest: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-color"];
    if let Some(flag) = whitespace.diff_flag() {
        args.push(flag);
    }
    args.extend_from_slice(rest);
    args
}

fn untracked(git: &mut Git, path: Option<&str>) -> Result<Vec<String>, String> {
    let mut args = vec!["ls-files", "--others", "--exclude-standard", "-z"];
    if let Some(path) = path {
        args.extend(["--", path]);
    }
    let raw = git.ok(&args)?;
    Ok(String::from_utf8_lossy(&raw).split('\0').filter(|p| !p.is_empty()).map(str::to_owned).collect())
}

/// The patch git prints for `patch_args`, and its full size, counting what the cap dropped.
fn fetch_patch(git: &mut Git, patch_args: &[&str]) -> Result<(Vec<u8>, u64), String> {
    let output = git.run(patch_args, None)?;
    if output.exit_code != Some(0) {
        return Err(crate::git::failure("diff", &output));
    }
    let size = output.stdout.len() as u64 + output.dropped;
    Ok((output.stdout, size))
}

/// Whether the change is nothing once whitespace is ignored.
fn changes_only_whitespace(git: &mut Git, target: &[&str], path_args: &[&str]) -> Result<bool, String> {
    let mut quiet = diff_args(Whitespace::IgnoreAll, &["--quiet"]);
    quiet.extend(target);
    quiet.extend(path_args);
    Ok(git.run(&quiet, None)?.exit_code == Some(0))
}

/// `git.diff`.
pub fn tool(git: &mut Git, repo: &Repo, args: &DiffArgs, limits: &Limits) -> Result<Value, String> {
    let target = target(git, repo, args.against)?;
    let target: Vec<&str> = target.iter().map(String::as_str).collect();
    let fresh = if args.against == Against::Head { untracked(git, args.path.as_deref())? } else { Vec::new() };
    if let Some(path) = &args.path
        && fresh.iter().any(|p| p == path)
    {
        return untracked_file(git, path, args.whitespace, limits);
    }
    let path_args: Vec<&str> = args.path.as_deref().map(|p| vec!["--", p]).unwrap_or_default();
    let mut numstat = diff_args(args.whitespace, &["--numstat", "-z"]);
    numstat.extend(&target);
    numstat.extend(&path_args);
    let files = parse_numstat(&git.ok(&numstat)?);
    let added: u64 = files.iter().filter_map(|f| f.added).sum();
    let removed: u64 = files.iter().filter_map(|f| f.removed).sum();
    let binary = args.path.is_some() && files.iter().any(FileStat::binary);
    let context = format!("-U{}", limits.diff_context);
    let mut patch_args = diff_args(args.whitespace, &[context.as_str()]);
    patch_args.extend(&target);
    patch_args.extend(&path_args);
    let (patch, size) = if binary || files.is_empty() { (Vec::new(), 0) } else { fetch_patch(git, &patch_args)? };
    let whitespace_only = !patch.is_empty() && args.whitespace == Whitespace::All && changes_only_whitespace(git, &target, &path_args)?;
    let mut answer = json!({ "against": against_name(args.against), "added": added, "removed": removed, "binary": binary, "whitespace": args.whitespace.name(), "whitespaceOnly": whitespace_only });
    let whole_too_large = args.path.is_none() && size > limits.max_diff_bytes as u64;
    let (text, truncated) = if whole_too_large { (String::new(), true) } else { cut_patch(&patch, 0, limits.max_agent_diff_bytes) };
    answer["patch"] = json!(text);
    answer["truncated"] = json!(truncated || (size as usize) > patch.len());
    describe_scope(&mut answer, args, &files, &fresh);
    if whole_too_large {
        answer["hint"] = json!(format!(
            "the whole change is {} KB, above the setting Largest diff shown (maxDiffKB, {} KB): only the files are listed; ask for one path at a time",
            size / 1024,
            limits.max_diff_bytes / 1024
        ));
    } else if truncated {
        answer["hint"] = json!(cut_hint(limits));
    } else if binary {
        answer["note"] = json!("a binary file: no patch");
    }
    Ok(answer)
}

/// What the answer says of the path asked for, or of the files of the whole change.
fn describe_scope(answer: &mut Value, args: &DiffArgs, files: &[FileStat], fresh: &[String]) {
    match &args.path {
        Some(path) => {
            answer["path"] = json!(path);
            if let Some(from) = files.first().and_then(|f| f.from.clone()) {
                answer["from"] = json!(from);
            }
            if files.is_empty() {
                answer["note"] = json!(format!("{path} has no change {}", against_phrase(args.against)));
            }
        }
        None => {
            answer["files"] = json!(files.iter().map(FileStat::to_json).collect::<Vec<_>>());
            if !fresh.is_empty() {
                answer["untracked"] = json!(fresh);
            }
        }
    }
}

/// One untracked file against nothing: `git diff --no-index`, which exits 1 when they differ.
fn untracked_file(git: &mut Git, path: &str, whitespace: Whitespace, limits: &Limits) -> Result<Value, String> {
    let numstat = git.run(&diff_args(whitespace, &["--no-index", "--numstat", "-z", "--", "/dev/null", path]), None)?;
    if numstat.exit_code.is_some_and(|c| c > 1) {
        return Err(crate::git::failure("diff", &numstat));
    }
    let stat = parse_numstat(&numstat.stdout).into_iter().next();
    let binary = stat.as_ref().is_some_and(FileStat::binary);
    let context = format!("-U{}", limits.diff_context);
    let (patch, truncated) = if binary {
        (String::new(), false)
    } else {
        let output = git.run(&diff_args(whitespace, &["--no-index", context.as_str(), "--", "/dev/null", path]), None)?;
        if output.exit_code.is_some_and(|c| c > 1) {
            return Err(crate::git::failure("diff", &output));
        }
        cut_patch(&output.stdout, output.dropped, limits.max_agent_diff_bytes)
    };
    let mut answer = json!({
        "path": path, "against": "head", "untracked": true, "patch": patch,
        "added": stat.as_ref().and_then(|s| s.added).unwrap_or(0), "removed": 0,
        "binary": binary, "truncated": truncated, "whitespace": whitespace.name(), "whitespaceOnly": false,
    });
    if truncated {
        answer["hint"] = json!(cut_hint(limits));
    }
    Ok(answer)
}

fn against_name(against: Against) -> &'static str {
    match against {
        Against::Head => "head",
        Against::Staged => "staged",
        Against::Base => "base",
    }
}

fn against_phrase(against: Against) -> &'static str {
    match against {
        Against::Staged => "staged",
        _ => "against HEAD",
    }
}
