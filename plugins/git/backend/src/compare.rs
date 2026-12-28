//! The Git tab's comparison of two refs, as a pull request shows it (wiki: Git plugin › The tab and
//! the panes; README › Compare): `/w/<ws>/git?view=compare&base=<ref>&head=<ref>` lists the files
//! changed between the merge base of `base` and `head`, and `head` (`git diff base...head`), with
//! their counts; `/w/<ws>/git/<path>?view=compare&base=…&head=…` shows one file's diff in `ui-diff`.
//! Read-only, in the workspace folder, never fetching: a ref that is not in the repository is said,
//! with the advice to fetch it first.
//!
//! - `compare { base, head }`: each ref checked as `git check-ref-format --allow-onelevel` would
//!   (and never starting with `-`), then resolved with `rev-parse --verify --end-of-options
//!   <ref>^{commit}`, the branch of that name first (a tag of the same name does not hide it); a
//!   name no ref has falls back to the one remote-tracking branch of that name (`origin/<ref>`).
//!   Every later command names commits by their full hash only. `base` may also be git's empty
//!   tree ([`EMPTY_TREES`]): the head is then compared with nothing, as a first commit is shown.
//! - `compare.file { base, head, path, from? , whitespace? }`: `base` (the merge base) and `head`
//!   are full hashes from `compare`'s answer; `ui-diff` then reads each side through `side.open`
//!   with `{ ref: "commit", commit, path }`.

use serde_json::{Value, json};

use crate::diff::{FileStat, parse_numstat};
use crate::git::Git;
use crate::limits::{Limits, Whitespace};
use crate::paths::clip;
use crate::sides::{Object, parse_batch_check};

/// The longest ref name taken.
pub const MAX_REF: usize = 256;

/// A ref name `compare` takes: what `git check-ref-format --allow-onelevel` accepts (a branch, a
/// tag, `origin/x`, `refs/pull/12/head`, a commit hash, `HEAD`), never starting with `-`, at most
/// [`MAX_REF`] bytes. No revision syntax (`~`, `^`, `:`, `@{`, `..`): a comparison names refs.
pub fn ref_name(text: &str) -> Result<String, String> {
    let bad = |why: &str| Err(format!("{} is not a ref name: {why}", clip(text)));
    if text.is_empty() {
        return Err("the ref is empty: give a branch, a tag or a commit hash".to_owned());
    }
    if text.starts_with('-') {
        return bad("it may not start with -");
    }
    if text.len() > MAX_REF {
        return bad("it is longer than 256 bytes");
    }
    if let Some(c) = text.chars().find(|c| c.is_control() || c.is_whitespace() || matches!(c, '~' | '^' | ':' | '?' | '*' | '[' | '\\')) {
        return bad(&format!(
            "it may not hold {}",
            if c.is_control() || c.is_whitespace() { "spaces or control characters".to_owned() } else { c.to_string() }
        ));
    }
    if text.contains("..") || text.contains("@{") || text == "@" {
        return bad("it may not hold .. or @{, nor be @");
    }
    if text.starts_with('/') || text.ends_with('/') || text.contains("//") || text.ends_with('.') {
        return bad("it may not start or end with /, hold //, or end with .");
    }
    if text.split('/').any(|part| part.starts_with('.') || part.ends_with(".lock")) {
        return bad("no part of it may start with . or end with .lock");
    }
    Ok(text.to_owned())
}

/// A full commit hash (SHA-1 or SHA-256), lowercase, as `compare` answers it.
pub fn commit_id(text: &str) -> Result<String, String> {
    let hex = text.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    if hex && (text.len() == 40 || text.len() == 64) { Ok(text.to_owned()) } else { Err(format!("{} is not a full commit hash", clip(text))) }
}

/// Git's empty tree, in a SHA-1 and a SHA-256 repository: the base of a repository's first commit,
/// which has no parent. git knows it without the object being stored.
pub const EMPTY_TREES: [&str; 2] = ["4b825dc642cb6eb9a060e54bf8d69288fbee4904", "6ef19b41225c5369f1c104d45d8d85efa9b057b53b14b4b9b939dd74decc5321"];

/// Whether `id` is git's empty tree.
pub fn is_empty_tree(id: &str) -> bool {
    EMPTY_TREES.contains(&id)
}

/// The empty tree of the repository `commit` (a full hash) belongs to, by the hash's length.
pub fn empty_tree_for(commit: &str) -> &'static str {
    if commit.len() == 64 { EMPTY_TREES[1] } else { EMPTY_TREES[0] }
}

/// The merge base of the commits `base` and `head` (full hashes); None when they have no common
/// history. A base that is the empty tree is its own: the head is compared with nothing.
pub(crate) fn merge_base(git: &mut Git, base: &str, head: &str) -> Result<Option<String>, String> {
    if is_empty_tree(base) {
        return Ok(Some(base.to_owned()));
    }
    let out = git.run(&["merge-base", base, head], None)?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if out.exit_code == Some(1) || (out.exit_code == Some(0) && commit_id(&id).is_err()) {
        return Ok(None);
    }
    if out.exit_code != Some(0) {
        return Err(crate::git::failure("merge-base", &out));
    }
    Ok(Some(id))
}

/// A ref resolved: the commit it names, and the remote-tracking branch it was found as, if any.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    pub commit: String,
    pub via: Option<String>,
}

/// The full hash of the commit `name` names (a ref, a hash, a revision), None when the repository has none.
pub(crate) fn verify(git: &mut Git, name: &str) -> Result<Option<String>, String> {
    let object = format!("{name}^{{commit}}");
    let out = git.run(&["rev-parse", "--verify", "--quiet", "--end-of-options", &object], None)?;
    let id = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    Ok((out.exit_code == Some(0) && commit_id(&id).is_ok()).then_some(id))
}

/// The remote-tracking branches named `<remote>/<name>`, full names (`refs/remotes/origin/x`).
pub fn remote_matches(listing: &str, name: &str) -> Vec<String> {
    let tail = format!("/{name}");
    listing
        .lines()
        .map(str::trim)
        .filter(|r| {
            r.strip_prefix("refs/remotes/").and_then(|rest| rest.strip_suffix(tail.as_str())).is_some_and(|remote| !remote.is_empty() && !remote.contains('/'))
        })
        .map(str::to_owned)
        .collect()
}

/// Resolves a checked ref name to a commit; None when the repository has no such commit. A branch
/// wins over a tag of the same name (git alone takes the tag): a comparison names branches first,
/// and the pickers list them. Every caller resolves through here, so they all agree.
pub fn resolve(git: &mut Git, name: &str) -> Result<Option<Resolved>, String> {
    // HEAD, a full ref name (`refs/…`) and a hash name one thing only.
    let short = name != "HEAD" && !name.starts_with("refs/") && commit_id(name).is_err();
    if short && let Some(commit) = verify(git, &format!("refs/heads/{name}"))? {
        return Ok(Some(Resolved { commit, via: None }));
    }
    if let Some(commit) = verify(git, name)? {
        return Ok(Some(Resolved { commit, via: None }));
    }
    let listing = git.ok(&["for-each-ref", "--format=%(refname)", "refs/remotes"])?;
    let found = remote_matches(&String::from_utf8_lossy(&listing), name);
    let [only] = found.as_slice() else { return Ok(None) };
    Ok(verify(git, only)?.map(|commit| Resolved { commit, via: Some(only.trim_start_matches("refs/remotes/").to_owned()) }))
}

/// A refusal `compare` answers, which the view draws: `bad-ref`, `missing-ref`, `no-merge-base`.
fn state(state: &str, message: String, which: Option<&str>) -> Value {
    let mut answer = json!({ "state": state, "message": message });
    if let Some(which) = which {
        answer["which"] = json!(which);
    }
    answer
}

/// Parses `--name-status -z`: `L NUL path NUL`, or for a rename or a copy `R100 NUL from NUL to NUL`.
pub fn parse_name_status(output: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(output);
    let mut parts = text.split('\0');
    let mut out = Vec::new();
    while let Some(status) = parts.next() {
        let status = status.trim_start_matches(['\n', '\r']);
        let Some(letter) = status.chars().next() else { continue };
        if matches!(letter, 'R' | 'C') {
            parts.next();
        }
        // No path: the record a cut list ([`listing`]) ends in.
        if let Some(path) = parts.next().filter(|path| !path.is_empty()) {
            out.push((letter.to_string(), path.to_owned()));
        }
    }
    out
}

/// A `-z` list git printed, and whether the runner cut it at its cap (`RunOutput.dropped`, 4 MiB).
/// A cut list ends inside a record: it is kept up to its last NUL (the parsers drop a record left
/// without its path), and whoever lists it answers `more: true`.
pub(crate) fn listing(git: &mut Git, args: &[&str]) -> Result<(Vec<u8>, bool), String> {
    let mut out = git.run(args, None)?;
    if out.exit_code != Some(0) {
        return Err(crate::git::failure(args.first().copied().unwrap_or("git"), &out));
    }
    let cut = out.dropped > 0;
    if cut {
        out.stdout.truncate(out.stdout.iter().rposition(|b| *b == 0).map_or(0, |last| last + 1));
    }
    Ok((out.stdout, cut))
}

/// The first `max` rows, the list a view draws. `keep` names a file that stays in it wherever it
/// sorts (the one an address opens, `review.open`'s `path`), in place of the last row.
pub(crate) fn capped(mut rows: Vec<Value>, max: usize, keep: Option<&str>) -> Vec<Value> {
    let beyond = keep.and_then(|path| rows.iter().skip(max).position(|row| row["path"].as_str() == Some(path)));
    let kept = beyond.map(|at| rows.swap_remove(max + at));
    rows.truncate(max.saturating_sub(usize::from(kept.is_some())));
    rows.extend(kept);
    rows
}

pub fn diff_base(whitespace: Whitespace) -> Vec<&'static str> {
    let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-color", "-M"];
    if let Some(flag) = whitespace.diff_flag() {
        args.push(flag);
    }
    args
}

/// Both sides of a comparison resolved, or the state answer for the one that is not.
pub fn resolve_sides(git: &mut Git, base: &str, head: &str) -> Result<Result<Vec<(String, Resolved)>, Value>, String> {
    let mut sides = Vec::new();
    for (which, given) in [("base", base), ("head", head)] {
        let name = match ref_name(given) {
            Ok(name) => name,
            Err(message) => return Ok(Err(state("bad-ref", message, Some(which)))),
        };
        if which == "base" && is_empty_tree(&name) {
            sides.push((name.clone(), Resolved { commit: name, via: None }));
            continue;
        }
        match resolve(git, &name)? {
            Some(found) => sides.push((name, found)),
            None => {
                let message = format!(
                    "{name} is not in this repository: fetch it first (Fetch in the branch switcher, or git fetch origin {name} in a terminal), then open the comparison again. Git does not fetch for a comparison"
                );
                return Ok(Err(state("missing-ref", message, Some(which))));
            }
        }
    }
    Ok(Ok(sides))
}

/// The handler `compare`; `keep` is a file its list keeps past the limit ([`capped`]).
pub fn compare(git: &mut Git, limits: &Limits, base: &str, head: &str, keep: Option<&str>) -> Result<Value, String> {
    let mut sides = match resolve_sides(git, base, head)? {
        Ok(sides) => sides,
        Err(answer) => return Ok(answer),
    };
    let (head_name, head_ref) = sides.pop().unwrap_or_default();
    let (base_name, base_ref) = sides.pop().unwrap_or_default();
    let Some(merge_base_id) = merge_base(git, &base_ref.commit, &head_ref.commit)? else {
        return Ok(state("no-merge-base", format!("{base_name} and {head_name} have no common history: there is no merge base to compare from"), None));
    };
    let range = [merge_base_id.as_str(), head_ref.commit.as_str(), "--"];
    let mut names = diff_base(Whitespace::All);
    names.extend(["--name-status", "-z"]);
    names.extend(range);
    let (names, names_cut) = listing(git, &names)?;
    let mut stats = diff_base(Whitespace::All);
    stats.extend(["--numstat", "-z"]);
    stats.extend(range);
    let (stats, stats_cut) = listing(git, &stats)?;
    let letters = parse_name_status(&names);
    let counted = parse_numstat(&stats);
    let rows = rows(&letters, &counted);
    let total = rows.len();
    let listed = capped(rows, limits.max_status_files, keep);
    let sum = |key: &str| counted.iter().filter_map(|f| if key == "added" { f.added } else { f.removed }).sum::<u64>();
    let side = |name: &str, r: &Resolved| {
        let mut side = json!({ "ref": name, "commit": r.commit, "short": r.commit.get(..7).unwrap_or(&r.commit) });
        if let Some(via) = &r.via {
            side["via"] = json!(via);
        }
        side
    };
    Ok(json!({
        "state": "ok",
        "base": side(&base_name, &base_ref),
        "head": side(&head_name, &head_ref),
        "mergeBase": merge_base_id,
        "files": listed,
        "total": total,
        "listed": listed.len(),
        "max": limits.max_status_files,
        "truncated": listed.len() < total,
        "more": names_cut || stats_cut,
        "added": sum("added"),
        "removed": sum("removed"),
    }))
}

/// The rows of the list: each file of `--name-status` with its counts from `--numstat`, by path.
pub fn rows(letters: &[(String, String)], counted: &[FileStat]) -> Vec<Value> {
    let by_path: std::collections::HashMap<&str, &FileStat> = counted.iter().map(|f| (f.path.as_str(), f)).collect();
    letters
        .iter()
        .map(|(letter, path)| {
            let mut row = json!({ "path": path, "letter": letter });
            if let Some(stat) = by_path.get(path.as_str()) {
                row["added"] = json!(stat.added.unwrap_or(0));
                row["removed"] = json!(stat.removed.unwrap_or(0));
                if stat.binary() {
                    row["binary"] = json!(true);
                }
                if let Some(from) = &stat.from {
                    row["from"] = json!(from);
                }
            }
            row
        })
        .collect()
}

/// The arguments of `compare.file`, checked.
pub struct FileArgs {
    pub base: String,
    pub head: String,
    pub path: String,
    pub from: Option<String>,
    pub whitespace: Whitespace,
}

/// A path a `cat-file --batch-check` line can carry: no line break.
pub fn one_line(path: &str) -> Result<(), String> {
    if path.contains(['\n', '\r']) { Err(format!("{} holds a line break: Git cannot compare it here", clip(path))) } else { Ok(()) }
}

/// The handler `compare.file`: what one file's diff compares, between the merge base and `head`.
pub fn file(git: &mut Git, limits: &Limits, args: &FileArgs) -> Result<Value, String> {
    let a_path = args.from.clone().unwrap_or_else(|| args.path.clone());
    one_line(&a_path)?;
    one_line(&args.path)?;
    let stdin = format!("{}:{a_path}\n{}:{}\n", args.base, args.head, args.path);
    let mut objects = parse_batch_check(&git.ok_with(&["cat-file", "--batch-check=%(objecttype) %(objectsize)"], Some(stdin.as_bytes()))?).into_iter();
    let side = |object: Option<Object>, commit: &str, path: &str| match object {
        Some(Object::Blob(size)) => (json!({ "ref": "commit", "commit": commit, "path": path, "size": size }), size, false),
        Some(Object::Other) => (json!({ "ref": "empty", "path": path, "size": null }), 0, true),
        _ => (json!({ "ref": "empty", "path": path, "size": 0 }), 0, false),
    };
    let (a, a_size, a_other) = side(objects.next(), &args.base, &a_path);
    let (b, b_size, b_other) = side(objects.next(), &args.head, &args.path);
    let mut paths = vec![args.base.as_str(), args.head.as_str(), "--"];
    if a_path != args.path {
        paths.push(&a_path);
    }
    paths.push(&args.path);
    let mut stat = diff_base(args.whitespace);
    stat.extend(["--numstat", "-z"]);
    stat.extend(&paths);
    let stat = parse_numstat(&git.ok(&stat)?).into_iter().find(|s| s.path == args.path);
    let binary = stat.as_ref().is_some_and(FileStat::binary);
    let no_change = args.whitespace != Whitespace::All && !binary && {
        let mut quiet = diff_base(args.whitespace);
        quiet.push("--quiet");
        quiet.extend(&paths);
        git.run(&quiet, None)?.exit_code == Some(0)
    };
    let mut answer = json!({
        "path": args.path,
        "base": args.base,
        "head": args.head,
        "a": a,
        "b": b,
        "added": stat.as_ref().and_then(|s| s.added).unwrap_or(0),
        "removed": stat.as_ref().and_then(|s| s.removed).unwrap_or(0),
        "binary": binary,
        "submodule": a_other || b_other,
        "tooLarge": a_size.max(b_size) > limits.max_diff_bytes as u64,
        "maxDiffKB": limits.max_diff_bytes / 1024,
        "whitespace": args.whitespace.name(),
        "noChange": no_change,
    });
    if let Some(from) = &args.from {
        answer["from"] = json!(from);
    }
    Ok(answer)
}
