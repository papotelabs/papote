//! Change bars in Files' editor (wiki: Git plugin › Files): the handler `line.changes`, Git's
//! contribution to `files.editor.changes`. Files calls it through the core's `slot.call` with
//! `{ workspace, slot, args: { path, language, rev, version | base, text? } }`: about the saved
//! file (`version`, on open and after a save) or, live while typing, about the text in the editor
//! (`text`, whole). It answers `{ items, rev }`, `rev` echoed so the editor drops a stale answer.
//!
//! The text is compared by lines against the file at HEAD, line endings normalised to `\n`. Each
//! item is `{ kind, from, to, title, count? }` on lines of the current text, 1-based and
//! inclusive: `added` (lines with none against them), `modified` (lines that replace others,
//! whether or not the old side was longer) and `removed` (`from == to` is the line the removed
//! ones followed, 0 for before line 1; `count` how many). A file not in HEAD, and not ignored, is
//! `added` whole; an unborn branch, a folder that is not a repository, a binary file, an ignored
//! file and a file above `maxBlameKB` have no item.
//!
//! HEAD's text is kept per path and commit ([`HeadCache`]), so typing runs no git after the first call
//! for a file; the diff is Myers' on lines, as Files' `textdiff.rs`
//! (`papote_plugin_support::linediff`).

use papote_plugin_support::linediff::{self, Hunk, lines};
use serde_json::{Value, json};

use crate::git::{Git, Repo, failure};
use crate::limits::Limits;
use crate::paths::{is_binary, repo_path};

/// The handler's name. (`changes` is the Changes pane's.)
pub const NAME: &str = "line.changes";
/// The editor draws at most this many items of one contribution (`MAX_ITEMS` of the shell's
/// `extensionItems.ts`).
pub const MAX_ITEMS: usize = 5_000;
/// Lines added plus lines removed past which the diff stops (its memory grows as their square):
/// the whole file is then one `modified` item.
pub const MAX_EDITS: usize = 1_000;
/// The files whose HEAD text is kept.
const KEPT: usize = 8;

/// What a file is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Baseline {
    /// The file at HEAD.
    Text(String),
    /// Not in HEAD and not ignored: every line is added.
    New,
    /// Nothing to compare: binary, too large, ignored, not a file.
    Nothing,
}

struct Entry {
    commit: String,
    path: String,
    base: Baseline,
}

/// HEAD's text of the files recently asked about, per commit.
#[derive(Default)]
pub struct HeadCache {
    entries: Vec<Entry>,
}

impl HeadCache {
    fn get(&mut self, commit: &str, path: &str) -> Option<Baseline> {
        let at = self.entries.iter().position(|e| e.commit == commit && e.path == path)?;
        let entry = self.entries.remove(at);
        let base = entry.base.clone();
        self.entries.push(entry);
        Some(base)
    }

    fn put(&mut self, commit: &str, path: &str, base: Baseline) {
        self.entries.retain(|e| e.path != path);
        self.entries.push(Entry { commit: commit.to_owned(), path: path.to_owned(), base });
        if self.entries.len() > KEPT {
            self.entries.remove(0);
        }
    }

    /// How many files are kept.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether none is kept.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// `text` as git compares it: line endings `\n`.
fn normalised(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// The hunks that turn `old` into `new`, by lines; `None` past [`MAX_EDITS`] changed lines.
pub fn hunks(old: &str, new: &str) -> Option<Vec<Hunk>> {
    linediff::hunks(old, new, MAX_EDITS)
}

/// The item of one hunk.
pub fn item(hunk: Hunk) -> Value {
    let (a0, a1, b0, b1) = hunk;
    if a0 == a1 {
        let n = b1 - b0;
        let title = if n == 1 { "1 line added".to_owned() } else { format!("{n} lines added") };
        json!({ "kind": "added", "from": b0 + 1, "to": b1, "title": title })
    } else if b0 == b1 {
        let n = a1 - a0;
        let title = if n == 1 { "1 line removed".to_owned() } else { format!("{n} lines removed") };
        json!({ "kind": "removed", "from": b0, "to": b0, "count": n, "title": title })
    } else {
        let (old, new) = (a1 - a0, b1 - b0);
        let title = format!("Modified: {old} {} became {new}", if old == 1 { "line" } else { "lines" });
        json!({ "kind": "modified", "from": b0 + 1, "to": b1, "title": title })
    }
}

/// The items of the changes from `old` to `new`, at most [`MAX_ITEMS`]. Past [`MAX_EDITS`] changed
/// lines, the whole of `new` is one `modified` item.
pub fn diff_items(old: &str, new: &str) -> Vec<Value> {
    let (old, new) = (normalised(old), normalised(new));
    match hunks(&old, &new) {
        Some(found) => found.into_iter().take(MAX_ITEMS).map(item).collect(),
        None => {
            let n = lines(&new).len();
            if n == 0 {
                return Vec::new();
            }
            vec![json!({ "kind": "modified", "from": 1, "to": n, "title": "Too many changes to mark line by line" })]
        }
    }
}

/// The one item of a file not in HEAD: all its `new` lines added; none for an empty text.
pub fn added_items(new: &str) -> Vec<Value> {
    let n = lines(new).len();
    if n == 0 { Vec::new() } else { vec![json!({ "kind": "added", "from": 1, "to": n, "title": "New file: not in HEAD" })] }
}

/// What `path` is compared with at `commit`: read from git once, then from the cache. Only what
/// HEAD's blob decides is kept; a path not in HEAD is asked again each time, as saving it or
/// taking it out of `.gitignore` changes the answer while HEAD stays.
fn baseline(git: &mut Git, cache: &mut HeadCache, limits: &Limits, commit: &str, path: &str) -> Result<Baseline, String> {
    if let Some(base) = cache.get(commit, path) {
        return Ok(base);
    }
    let object = format!("{commit}:{path}");
    let sized = git.run(&["cat-file", "-s", "--end-of-options", &object], None)?;
    if sized.exit_code != Some(0) {
        return not_in_head(git, path);
    }
    let base = read_blob(git, limits, &object, &sized.stdout)?;
    cache.put(commit, path, base.clone());
    Ok(base)
}

/// A path not in HEAD: new when git lists it as staged or untracked, nothing when it is ignored
/// or not there (`check-ignore` takes no literal pathspecs).
fn not_in_head(git: &mut Git, path: &str) -> Result<Baseline, String> {
    let listed = git.run(&["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", path], None)?;
    let known = listed.exit_code == Some(0) && listed.stdout.split(|b| *b == 0).any(|name| name == path.as_bytes());
    Ok(if known { Baseline::New } else { Baseline::Nothing })
}

/// HEAD's blob `object`, of the size `cat-file -s` printed, as the baseline: nothing when it is
/// above `maxBlameKB` or binary.
fn read_blob(git: &mut Git, limits: &Limits, object: &str, size: &[u8]) -> Result<Baseline, String> {
    let size = String::from_utf8_lossy(size).trim().parse::<u64>().unwrap_or(u64::MAX);
    if size > limits.max_blame_bytes {
        return Ok(Baseline::Nothing);
    }
    let blob = git.run(&["cat-file", "blob", object], None)?;
    if blob.exit_code != Some(0) {
        eprintln!("git: {}", failure("cat-file", &blob));
        return Ok(Baseline::Nothing);
    }
    if blob.dropped > 0 || is_binary(&blob.stdout) {
        return Ok(Baseline::Nothing);
    }
    Ok(Baseline::Text(String::from_utf8_lossy(&blob.stdout).into_owned()))
}

/// The text the editor shows: `args.text` when given (live), else the file in the working
/// folder. `None` when there is no such file, or it is binary or above `maxBlameKB`.
fn current_text(git: &Git, limits: &Limits, path: &str, args: &Value) -> Result<Option<String>, String> {
    if let Some(text) = args.get("text") {
        let text = text.as_str().ok_or("args.text must be a string")?;
        return Ok((text.len() as u64 <= limits.max_blame_bytes && !is_binary(text.as_bytes())).then(|| text.to_owned()));
    }
    let name = format!("{}/{path}", git.cwd.trim_end_matches('/'));
    if git.host().file_size(&name).is_none_or(|size| size > limits.max_blame_bytes) {
        return Ok(None);
    }
    Ok(git.host().read(&name).filter(|bytes| !is_binary(bytes)).map(|bytes| String::from_utf8_lossy(&bytes).into_owned()))
}

/// The answer with no item, as the call asked it (`rev` echoed when given).
pub fn empty(params: &Value) -> Value {
    let mut answer = json!({ "items": [] });
    if let Some(rev) = params["args"]["rev"].as_u64() {
        answer["rev"] = json!(rev);
    }
    answer
}

/// The handler `line.changes`: `{ items, rev? }` for the file `args.path`.
pub fn line_changes(git: &mut Git, repo: &Repo, limits: &Limits, cache: &mut HeadCache, params: &Value) -> Result<Value, String> {
    let args = &params["args"];
    let path = repo_path(args["path"].as_str().ok_or("args.path is required")?)?;
    let mut answer = empty(params);
    let Some(commit) = repo.head.as_deref() else {
        return Ok(answer);
    };
    let Some(current) = current_text(git, limits, &path, args)? else {
        return Ok(answer);
    };
    answer["items"] = Value::Array(match baseline(git, cache, limits, commit, &path)? {
        Baseline::Text(head) => diff_items(&head, &current),
        Baseline::New => added_items(&current),
        Baseline::Nothing => Vec::new(),
    });
    Ok(answer)
}
