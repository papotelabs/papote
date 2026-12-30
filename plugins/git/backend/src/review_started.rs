//! `review.started`: the reviews the person began, read from the marks' file alone
//! (`.git/papote-review.json`, `review_marks.rs`), for the Review pane's Started group and the
//! tab's Continue card. The file is enough: a review's key names its source (`review::key_of`, whose
//! ref names hold neither `:` nor `..`, so the key splits back), and each mark has its file and its
//! time. Nothing is computed per review but whether its refs and its worktree are still there (one
//! `git cat-file --batch-check` for all the refs, one file check per worktree): how many files the
//! review has now, and which were edited since, is `review.open`'s, which the views ask for a few.

use papote_plugin_sdk::Args;
use serde_json::{Value, json};

use crate::compare::ref_name;
use crate::git::{Git, WORKSPACE};
use crate::review_marks::read_checked;
use crate::worktree;

/// `review.started`: the started reviews, newest mark first.
pub const STARTED: &str = "review.started";
/// The most reviews answered.
pub const STARTED_MAX: usize = 20;
/// The most reviews whose refs are checked: the newest ones; an older one past them is left out.
const CHECKED_MAX: usize = 100;

/// A ref name of a key, as `review::parse_source` would take it.
fn named(text: &str) -> Option<&str> {
    ref_name(text).ok().map(|_| text)
}

/// A worktree's slug of a key: empty for the main checkout (None), else a slug (Some), else unreadable.
fn slug(text: &str) -> Option<Option<&str>> {
    if text.is_empty() {
        Some(None)
    } else if worktree::is_slug(text) {
        Some(Some(text))
    } else {
        None
    }
}

/// The source a review's key names, as the views spell it; None for a key this reader does not know.
pub fn source_of_key(key: &str) -> Option<Value> {
    if let Some(rest) = key.strip_prefix("pr:") {
        let (number, base) = rest.split_once(':').map_or((rest, None), |(n, b)| (n, Some(b)));
        let number: u64 = number.parse().ok().filter(|n| *n >= 1)?;
        return match base {
            None => Some(json!({ "kind": "pr", "number": number })),
            Some(base) => Some(json!({ "kind": "pr", "number": number, "base": named(base)? })),
        };
    }
    if let Some(rest) = key.strip_prefix("folder:") {
        let (folder, base) = rest.split_once(':')?;
        let mut source = json!({ "kind": "folder", "base": named(base)? });
        if let Some(folder) = slug(folder)? {
            source["folder"] = json!(folder);
        }
        return Some(source);
    }
    let rest = key.strip_prefix("branches:")?;
    let (pair, folder) = rest.split_once("+uncommitted:").map_or((rest, None), |(p, s)| (p, Some(s)));
    let (base, head) = pair.split_once("...")?;
    let mut source = json!({ "kind": "branches", "base": named(base)?, "head": named(head)? });
    if let Some(folder) = folder {
        source["uncommitted"] = json!(true);
        if let Some(folder) = slug(folder)? {
            source["folder"] = json!(folder);
        }
    }
    Some(source)
}

/// One started review: its key, source, how many files it marked, and its newest mark.
struct Started {
    key: String,
    source: Value,
    viewed: usize,
    path: String,
    at: u64,
}

/// The refs a source needs; a pull request's own are fetched when it is opened.
fn refs_of(source: &Value) -> Vec<String> {
    ["base", "head"].iter().filter_map(|k| source[*k].as_str().map(str::to_owned)).collect()
}

/// Which of `names` git does not know, with one `cat-file --batch-check` for all of them.
fn missing(git: &mut Git, names: &[String]) -> Result<Vec<String>, String> {
    if names.is_empty() {
        return Ok(Vec::new());
    }
    let stdin: String = names.iter().map(|n| format!("{n}\n")).collect();
    let out = git.ok_with(&["cat-file", "--batch-check"], Some(stdin.as_bytes()))?;
    let text = String::from_utf8_lossy(&out);
    let lines: Vec<&str> = text.lines().collect();
    if lines.len() != names.len() {
        return Err(format!("git answered {} lines for {} refs", lines.len(), names.len()));
    }
    // `<name> missing`, or `<name> ambiguous`: either names no one commit.
    Ok(names.iter().zip(lines).filter(|(n, l)| l.trim() == format!("{n} missing") || l.trim() == format!("{n} ambiguous")).map(|(n, _)| n.clone()).collect())
}

/// `review.started {}`: `{ state: "ok", reviews: [{ key, source, viewed, last: { path, at } }], more }`,
/// newest mark first, at most [`STARTED_MAX`]. `viewed`: the files marked (some may have been edited
/// since); `at`: Unix seconds, null when the mark has none. A review whose worktree is gone, or whose
/// base or head git no longer knows, is left out.
pub fn started(git: &mut Git, params: &Value) -> Result<Value, String> {
    Args::new(params).only(&[])?;
    // A marks' file that cannot be read is said, never listed as nothing begun.
    let record = read_checked(git)?;
    let mut rows: Vec<Started> = Vec::new();
    for (key, review) in record["reviews"].as_object().into_iter().flatten() {
        let Some(files) = review["files"].as_object().filter(|f| !f.is_empty()) else { continue };
        let Some(source) = source_of_key(key) else { continue };
        let newest = files.iter().map(|(path, e)| (path, e["at"].as_u64().unwrap_or(0))).max_by(|a, b| a.1.cmp(&b.1).then_with(|| b.0.cmp(a.0)));
        let (path, at) = newest.map_or((String::new(), 0), |(p, at)| (p.clone(), at));
        rows.push(Started { key: key.clone(), source, viewed: files.len(), path, at });
    }
    rows.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.key.cmp(&b.key)));
    rows.truncate(CHECKED_MAX);
    rows.retain(|r| r.source["folder"].as_str().is_none_or(|slug| git.host().exists(&format!("{WORKSPACE}/{}", worktree::folder(slug)))));
    let mut names: Vec<String> = rows.iter().flat_map(|r| refs_of(&r.source)).collect();
    names.sort();
    names.dedup();
    let gone = missing(git, &names)?;
    rows.retain(|r| refs_of(&r.source).iter().all(|n| !gone.contains(n)));
    let more = rows.len() > STARTED_MAX;
    rows.truncate(STARTED_MAX);
    let reviews: Vec<Value> = rows
        .into_iter()
        .map(|r| json!({ "key": r.key, "source": r.source, "viewed": r.viewed, "last": { "path": r.path, "at": if r.at == 0 { Value::Null } else { json!(r.at) } } }))
        .collect();
    Ok(json!({ "state": "ok", "reviews": reviews, "more": more }))
}
