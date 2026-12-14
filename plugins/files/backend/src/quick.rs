//! Quick open and the palette (wiki: Files plugin › Quick open and search, decisions 11 and 18;
//! Core slot handlers › shell.search): the workspace's file names, matched by the letters typed.
//!
//! - `files.find { query, limit?, fresh? }`: the Ctrl P picker of the Files tab.
//! - `search.palette { workspace, query, seq, limit, context: { route }, locale? }`: Files'
//!   `shell.search` provider for Ctrl K: a "Files" group of file names (each a `file:` link,
//!   which the shell resolves through [`crate::links`]), then a "Search" group of two rows that
//!   are routes with hints: find in the open file (`?find=`), search in all files (`?search=`).
//!   Worded in the `locale`'s language ([`crate::words`]).
//!
//! Names come from `rg --files` when it runs, else Files' walk, with the `exclude` globs and
//! `.gitignore` applied as search applies them (decision 12). The list is kept for
//! [`LIST_FRESH_SECS`] so typing does not walk the folder again at each letter; Files' own
//! changes (a new file, a rename) drop it.

use crate::limits::Limits;
use crate::links::{encode, file_link, icon_of, path_of_route, route};
use crate::rg::{self, Programs, Scope};
use crate::walk::walk;
use crate::words::{fill, words};
use crate::workspace::{Unit, Workspace, clip, opt_usize};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How long a listing of the workspace's files is reused. Not a limit of the person's: it only
/// spares a walk per letter typed.
pub const LIST_FRESH_SECS: u64 = 10;
/// Results answered at most, whatever `limit` asks.
pub const MAX_RESULTS: usize = 200;

/// The file names of a root, as last listed.
#[derive(Default)]
pub struct FileList {
    files: Vec<String>,
    at: Option<Instant>,
    /// The root listed ([`Workspace::folder`]): another root lists again.
    folder: String,
}

impl FileList {
    /// Forgets the listing: the next query lists again.
    pub fn drop_list(&mut self) {
        self.at = None;
    }

    fn get(&mut self, ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, fresh: bool) -> &[String] {
        if self.folder != ws.folder {
            // Another root: the last list is not its own, even to fall back on.
            *self = FileList {
                folder: ws.folder.clone(),
                ..FileList::default()
            };
        }
        let stale = self.at.is_none_or(|at| fresh || at.elapsed() > Duration::from_secs(LIST_FRESH_SECS));
        if stale {
            self.files = match rg::files(
                programs,
                limits,
                &Scope {
                    root: ws,
                    dir: ".",
                    glob: None,
                },
            ) {
                Ok(f) => f,
                // Files' own walk would take longer still: the last list stays, listed again next time.
                Err(why) if rg::is_final(&why) => {
                    eprintln!("files: listing the files took too long ({why})");
                    self.at = None;
                    return &self.files;
                }
                Err(why) => {
                    eprintln!("files: listing without rg ({why})");
                    let walked = walk(ws, limits, "", None, programs.deadline());
                    if walked.partial {
                        // What was found until the handler's time; listed again next time.
                        self.files = walked.files.into_iter().map(|(r, _)| r).collect();
                        self.at = None;
                        return &self.files;
                    }
                    walked.files.into_iter().map(|(r, _)| r).collect()
                }
            };
            self.at = Some(Instant::now());
        }
        &self.files
    }
}

/// How well `query` matches `path`: `None` when its letters are not all there, in order. A
/// match within the file name beats one across folders; runs of letters and letters at the
/// start of a word count more; a shorter path wins a tie.
pub fn score(query: &str, path: &str) -> Option<i64> {
    let q: Vec<char> = query.chars().filter(|c| !c.is_whitespace()).flat_map(char::to_lowercase).collect();
    if q.is_empty() {
        return Some(0);
    }
    let name_at = path.rfind('/').map_or(0, |i| i + 1);
    let in_name = subsequence(&q, &path[name_at..]).map(|s| s + 1000);
    let in_path = subsequence(&q, path);
    in_name.or(in_path).map(|s| s - path.len() as i64)
}

/// Whether `c` starts a word: first of the text, after a separator, or a capital after a lower case.
fn starts_word(prev: Option<char>, c: char) -> bool {
    prev.is_none_or(|p| matches!(p, '/' | '_' | '-' | '.' | ' ') || (p.is_lowercase() && c.is_uppercase()))
}

/// Scores `q` as a subsequence of `text`, case aside; `None` when it is not one.
fn subsequence(q: &[char], text: &str) -> Option<i64> {
    let mut score = 0i64;
    let mut qi = 0;
    let mut prev_hit = false;
    let mut prev: Option<char> = None;
    for c in text.chars() {
        if qi == q.len() {
            break;
        }
        let lower = c.to_lowercase().next().unwrap_or(c);
        if lower == q[qi] {
            score += 10 + if prev_hit { 15 } else { 0 } + if starts_word(prev, c) { 20 } else { 0 };
            qi += 1;
            prev_hit = true;
        } else {
            prev_hit = false;
        }
        prev = Some(c);
    }
    (qi == q.len()).then_some(score)
}

/// `main.rs:12` names line 12 of what `main.rs` finds.
pub fn split_line(query: &str) -> (&str, Option<usize>) {
    match query.rsplit_once(':') {
        Some((q, n)) if !q.is_empty() => match n.trim().parse::<usize>() {
            Ok(line) if line >= 1 => (q, Some(line)),
            _ => (query, None),
        },
        _ => (query, None),
    }
}

/// The best `limit` paths for `query`, best first, and how many matched in all.
pub fn best(files: &[String], query: &str, limit: usize) -> (Vec<(String, i64)>, usize) {
    let mut hits: Vec<(String, i64)> = files.iter().filter_map(|p| score(query, p).map(|s| (p.clone(), s))).collect();
    let total = hits.len();
    hits.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    hits.truncate(limit);
    (hits, total)
}

fn limit_of(args: &Args, default: usize) -> Result<usize, String> {
    Ok(opt_usize(args, "limit", 1)?.unwrap_or(default).min(MAX_RESULTS))
}

/// `files.find { query, limit?, fresh? }`: `{ files: [{ path, line? }], total }`.
pub fn find(ws: &Workspace, limits: &Limits, list: &mut FileList, programs: &mut dyn Programs, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["query", "limit", "fresh"], "this tool")?;
    ws.check()?;
    let query = args.opt_string("query")?.unwrap_or_default();
    let limit = limit_of(&args, 50)?;
    let (q, line) = split_line(query.trim());
    let files = list.get(ws, limits, programs, args.flag("fresh")?);
    let (hits, total) = best(files, q, limit);
    let files: Vec<Value> = hits
        .into_iter()
        .map(|(path, _)| match line {
            Some(n) => json!({ "path": path, "line": n }),
            None => json!({ "path": path }),
        })
        .collect();
    Ok(json!({ "files": files, "total": total }))
}

/// `search.palette`: the provider's answer for one query of the Ctrl K palette.
pub fn palette(ws: &Workspace, limits: &Limits, list: &mut FileList, programs: &mut dyn Programs, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["workspace", "query", "seq", "limit", "context", "locale"], "this tool")?;
    let workspace = args.string("workspace")?;
    let query = args.string("query")?;
    let seq = params.get("seq").cloned().unwrap_or(Value::Null);
    let limit = limit_of(&args, 8)?;
    let w = words(args.opt_string("locale")?);
    let trimmed = query.trim();
    if trimmed.is_empty() || ws.check().is_err() {
        return Ok(json!({ "seq": seq, "results": [] }));
    }
    let (q, line) = split_line(trimmed);
    let (hits, total) = best(list.get(ws, limits, programs, false), q, limit);
    let mut results: Vec<Value> = hits
        .iter()
        .map(|(path, s)| {
            let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
            let (title, target) = match line {
                Some(n) => (format!("{name}:{n}"), file_link(path, Some(n))),
                None => (name.to_owned(), file_link(path, None)),
            };
            let mut r =
                json!({ "id": format!("file:{path}"), "group": w.files_group, "title": title, "icon": icon_of(path, false), "target": target, "score": s });
            if !folder.is_empty() {
                r["detail"] = json!(folder);
            }
            r
        })
        .collect();
    // Decision 18: the "Search" group, after the files, never the palette's default.
    let open = params["context"]["route"]
        .as_str()
        .and_then(|r| path_of_route(workspace, r))
        .and_then(|p| ws.resolve(&p).ok())
        .filter(|t| t.abs.is_file())
        .map(|t| t.rel);
    let shown = clip(trimmed, 60, Unit::Chars);
    let hint = encode(trimmed);
    if let Some(file) = &open {
        let name = file.rsplit('/').next().unwrap_or(file);
        results.push(json!({
            "id": "find", "group": w.search_group, "title": fill(w.find_in, &[("query", shown.as_str()), ("name", name)]), "icon": "search",
            "action": { "route": format!("{}?find={hint}", route(workspace, file)) }, "secondary": true, "shortcut": "Alt+Enter",
        }));
    }
    let base = route(workspace, open.as_deref().unwrap_or(""));
    results.push(json!({
        "id": "all", "group": w.search_group, "title": fill(w.search_all, &[("query", shown.as_str())]), "icon": "search",
        "action": { "route": format!("{base}?search={hint}") }, "secondary": true,
    }));
    Ok(json!({ "seq": seq, "results": results, "more": total - hits.len() }))
}
