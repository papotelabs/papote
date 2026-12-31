//! `search` (wiki: Files plugin › files.search, Search in one file).
//!
//! - `path` names one file: its matching lines, numbered, bounded by `maxMatches`, with
//!   `context`, `total`, `more` and the file's `version` (decision 17); works on a file over
//!   `maxReadKB`, read a line at a time.
//! - a folder, a glob or no `path`: counts per file first; `lines` adds the matching lines.
//! - `names`: file names, not contents.
//!
//! Folders and globs are searched with `rg` when the runner can run it, else by Files' own walk
//! ([`crate::walk`]). Counts are matching lines, as `rg --count` gives them. Every answer is
//! kept under `maxReadKB` (STOPGAP d: no core result cap yet).

use crate::ignore::is_glob;
use crate::limits::{Limits, MAX_CONTEXT, MAX_MATCHES, to_usize};
use crate::pattern::note_plain;
use crate::ranges::ranges;
use crate::read::{Answer, binary_value};
use crate::rg::{self, Programs, Query, Scope};
use crate::walk::{walk, walk_each};
use crate::workspace::{Target, Unit, Workspace, byte_cut, clip, head, io_error, is_binary, line_text, opt_usize, scan};
use papote_plugin_sdk::Args;
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::time::Instant;

/// Entries listed of each kind of skip; the rest is counted.
fn listed(mut v: Vec<String>, cap: usize) -> Value {
    let more = v.len().saturating_sub(cap);
    v.truncate(cap);
    if more > 0 {
        v.push(format!("… and {more} more"));
    }
    json!(v)
}

fn matcher(q: &Query) -> Result<Regex, String> {
    let pattern = if q.regex { q.pattern.to_owned() } else { regex::escape(q.pattern) };
    RegexBuilder::new(&pattern)
        .case_insensitive(!q.case_sensitive)
        .build()
        .map_err(|e| format!("invalid regex: {e}"))
}

/// Where a search starts: the folder (or file) `path` names, or for a glob its fixed folder, and
/// the glob itself, resolved in the workspace.
fn search_root(ws: &Workspace, path: &str) -> Result<(Target, Option<String>), String> {
    if !is_glob(path) {
        return Ok((ws.resolve(path)?, None));
    }
    let norm = path.replace('\\', "/");
    let segs: Vec<&str> = norm.split('/').collect();
    let fixed = segs.iter().take_while(|s| !is_glob(s)).count();
    let dir = ws.resolve(&segs[..fixed].join("/"))?;
    let pattern = ws.resolve(&norm)?.rel;
    Ok((dir, Some(pattern)))
}

/// The agent's tool: [`search_value`] as text, saying so when it found nothing for a plain query
/// that reads as a pattern ([`crate::pattern`]). The Files tab has a regex switch instead.
pub fn search(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, args: &Args) -> Answer {
    let mut answer = search_value(ws, limits, programs, args)?;
    if !args.flag("regex")? {
        note_plain(&mut answer, args.string("query")?);
    }
    Ok(answer.to_string())
}

/// The search's answer as JSON: the tool sends it as text, the Files tab's handlers as it is.
pub fn search_value(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, args: &Args) -> Result<Value, String> {
    search_marked(ws, limits, programs, args, false)
}

/// [`search_value`], with `marks` for the Files tab's `search.file`: each line of one file then
/// carries the `ranges` of its matches ([`crate::ranges`]). The agent's answer never has them.
pub fn search_marked(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, args: &Args, marks: bool) -> Result<Value, String> {
    args.only_for(
        &["query", "names", "path", "regex", "caseSensitive", "lines", "context", "maxMatches"],
        "this tool",
    )?;
    let pattern = args.string("query")?;
    let names = args.flag("names")?;
    let q = Query {
        pattern,
        regex: args.flag("regex")?,
        case_sensitive: args.flag("caseSensitive")?,
    };
    let re = matcher(&q)?;
    // Above the maxima the answer would only be cut: they are taken as the maxima.
    let max = opt_usize(args, "maxMatches", 1)?
        .unwrap_or(limits.search_max_matches)
        .min(to_usize(MAX_MATCHES));
    let context = opt_usize(args, "context", 0)?.unwrap_or(limits.search_context).min(to_usize(MAX_CONTEXT));
    let want_lines = args.flag("lines")?;
    let path = args.opt_string("path")?.unwrap_or_default();
    let (dir, glob) = search_root(ws, path)?;
    let meta = std::fs::metadata(&dir.abs).map_err(|e| io_error(if dir.rel.is_empty() { "." } else { &dir.rel }, &e))?;
    if meta.is_file() {
        if names {
            return Err(format!("{}: names searches file names in a folder or a glob, not one file", dir.rel));
        }
        if pattern.is_empty() {
            return Err("query is empty".into());
        }
        let mut found = Collector::new(limits.line_cap(max), context, max, limits.max_read_len());
        found.marks = marks.then(|| re.clone());
        return one_file(&dir.abs, &dir.rel, &re, found);
    }
    if !names && pattern.is_empty() {
        return Err("query is empty".into());
    }
    let scope = Scope {
        root: ws,
        dir: if dir.rel.is_empty() { "." } else { &dir.rel },
        glob: glob.as_deref(),
    };
    let found = if names {
        by_names(ws, limits, programs, &scope, &re)?
    } else {
        across(
            ws,
            limits,
            programs,
            &Across {
                scope,
                q: &q,
                re: &re,
                want_lines,
                max,
            },
        )?
    };
    Ok(found)
}

/// The lines a one-file search answers: each match with the lines of context round it, at most
/// `budget` bytes of them, so the answer stays under `maxReadKB` and the 4 MiB line.
struct Collector {
    cap: usize,
    context: usize,
    max: usize,
    budget: usize,
    /// Bytes of `matches` so far.
    used: usize,
    matches: Vec<Value>,
    /// The lines just before the next match, cut to `cap`, kept while they may be its leading
    /// context.
    before: VecDeque<(usize, String)>,
    total: usize,
    shown: usize,
    /// Lines of trailing context still owed after the last match.
    after: usize,
    last: usize,
    /// With the regex that found them, each line carries the `ranges` of its matches (the Files
    /// tab's `search.file`); a line of context, none.
    marks: Option<Regex>,
}

impl Collector {
    fn new(cap: usize, context: usize, max: usize, budget: usize) -> Self {
        Self {
            cap,
            context,
            max,
            budget,
            used: 0,
            matches: Vec::new(),
            before: VecDeque::new(),
            total: 0,
            shown: 0,
            after: 0,
            last: 0,
            marks: None,
        }
    }

    fn push(&mut self, n: usize, text: &str, hit: bool) {
        let mut e = json!({ "line": n, "text": clip(text, self.cap, Unit::Bytes) });
        if hit && self.context > 0 {
            e["match"] = json!(true);
        }
        if let Some(re) = &self.marks {
            let found = if hit { ranges(re, text, byte_cut(text, self.cap)) } else { Vec::new() };
            e["ranges"] = json!(found);
        }
        self.used += e.to_string().len() + 1;
        self.matches.push(e);
    }

    fn full(&self) -> bool {
        self.used >= self.budget
    }

    /// Takes line `n`: a match is kept with its leading context, a line after one while context is
    /// owed, any other is remembered as possible leading context. Once the answer has its
    /// `budget`, matches are only counted.
    fn take(&mut self, n: usize, text: String, hit: bool) {
        self.total += usize::from(hit);
        if hit && self.shown < self.max && !self.full() {
            self.shown += 1;
            for (ln, t) in std::mem::take(&mut self.before) {
                if ln > self.last {
                    self.push(ln, &t, false);
                }
            }
            self.push(n, &text, true);
            self.last = n;
            self.after = self.context;
        } else if self.after > 0 && !self.full() {
            // A match past `maxMatches` inside the trailing context is sent all the same: it
            // counts as shown, so `more` stays what was not returned.
            self.shown += usize::from(hit);
            self.push(n, &text, hit);
            self.last = n;
            self.after -= 1;
        } else if self.context > 0 && !self.full() {
            self.before.push_back((n, clip(&text, self.cap, Unit::Bytes)));
            if self.before.len() > self.context {
                self.before.pop_front();
            }
        }
    }
}

/// Decision 17: the matching lines of one file.
fn one_file(abs: &Path, rel: &str, re: &Regex, mut found: Collector) -> Result<Value, String> {
    let first = head(abs).map_err(|e| io_error(rel, &e))?;
    if is_binary(&first) {
        let size = std::fs::metadata(abs).map(|m| m.len()).unwrap_or(0);
        return binary_value(abs, rel, &first, size);
    }
    let (version, _) = scan(abs, |n, raw| {
        let (text, _) = line_text(raw);
        let hit = re.is_match(&text);
        found.take(n, text, hit);
        true
    })
    .map_err(|e| io_error(rel, &e))?;
    let Collector { matches, total, shown, .. } = found;
    let note = match total {
        0 => "0 matches".to_owned(),
        t if shown == t => format!("{t} match{}", if t == 1 { "" } else { "es" }),
        t => format!("{t} matches, {shown} shown; {} more: narrow the query or give maxMatches", t - shown),
    };
    let mut answer = json!({ "path": rel, "version": version, "total": total, "matches": matches, "note": note });
    if total > shown {
        answer["more"] = json!(total - shown);
    }
    Ok(answer)
}

/// The matching lines of one file found by a walk, up to `max`, and their count.
fn grep_file(abs: &Path, re: &Regex, want: usize, cap: usize) -> std::io::Result<(usize, Vec<Value>)> {
    let mut count = 0;
    let mut lines = Vec::new();
    scan(abs, |n, raw| {
        let (text, _) = line_text(raw);
        if re.is_match(&text) {
            count += 1;
            if lines.len() < want {
                lines.push(json!({ "line": n, "text": clip(&text, cap, Unit::Bytes) }));
            }
        }
        true
    })?;
    Ok((count, lines))
}

/// A search across files: where, what, and how much of it to answer.
struct Across<'a> {
    scope: Scope<'a>,
    q: &'a Query<'a>,
    re: &'a Regex,
    /// With the matching lines of each file, up to `max`.
    want_lines: bool,
    max: usize,
}

/// Counts first across files; with `lines`, the matching lines of each, up to `max`.
fn across(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, a: &Across) -> Result<Value, String> {
    let cap = limits.line_cap(a.max);
    let mut partial = false;
    let (mut files, skipped, by) = match with_rg(limits, programs, a, cap) {
        Ok((files, skipped)) => (files, skipped, "rg".to_owned()),
        Err(why) if rg::is_final(&why) => return Err(too_long(&why)),
        Err(why) => {
            eprintln!("files: searching without rg ({why})");
            let (files, skipped, cut) = by_walk(ws, limits, a, cap, programs.deadline());
            partial = cut;
            (files, skipped, format!("files (without rg: {why})"))
        }
    };
    let total_files = files.len();
    let matches: usize = files.iter().map(|f| f["count"].as_u64().unwrap_or(0) as usize).sum();
    let more_files = bound(&mut files, limits.max_read_len());
    let mut answer = json!({
        "files": files, "matches": matches, "skipped": skipped, "searchedWith": by,
        "note": format!("{matches} matching lines in {total_files} files"),
    });
    if total_files == 0 {
        answer["note"] = json!("0 files");
    }
    if more_files > 0 {
        answer["moreFiles"] = json!(more_files);
    }
    if partial {
        mark_partial(&mut answer);
    }
    Ok(answer)
}

/// An answer cut at the call's time: what was found until then.
fn mark_partial(answer: &mut Value) {
    answer["partial"] = json!(true);
    let note = answer["note"].as_str().unwrap_or_default().to_owned();
    answer["note"] = json!(format!(
        "{note}; partial: the search stopped at its time, narrow it with path (a folder or a glob)"
    ));
}

/// The files of a search made by rg, and what it skipped.
fn with_rg(limits: &Limits, programs: &mut dyn Programs, a: &Across, cap: usize) -> Result<(Vec<Value>, Value), String> {
    let counts = rg::counts(programs, limits, &a.scope, a.q)?;
    // The matching lines by file, grouped once.
    let mut lines: HashMap<String, Vec<Value>> = HashMap::new();
    if a.want_lines {
        for (path, n, text) in rg::lines(programs, limits, &a.scope, a.q, a.max)? {
            lines.entry(path).or_default().push(json!({ "line": n, "text": clip(&text, cap, Unit::Bytes) }));
        }
    }
    let files: Vec<Value> = counts
        .into_iter()
        .map(|(path, count)| {
            let mut f = json!({ "path": path, "count": count });
            if a.want_lines {
                f["lines"] = json!(lines.remove(&path).unwrap_or_default());
            }
            f
        })
        .collect();
    let note = format!(
        "rg skipped what the excluded globs ({}), .gitignore and binary detection leave out, without naming it",
        limits.exclude.join(", ")
    );
    Ok((files, skipped(None, None, None, note)))
}

/// Whether the file at `abs` is readable text; a binary one is added to `binary`, an unreadable one logged.
fn is_text(rel: &str, abs: &Path, binary: &mut Vec<String>) -> bool {
    match head(abs) {
        Ok(h) if is_binary(&h) => {
            binary.push(rel.to_owned());
            false
        }
        Ok(_) => true,
        Err(e) => {
            eprintln!("files: could not read {rel}: {e}");
            false
        }
    }
}

/// The entry of a file for the answer when the search finds a match in it, logging a failure.
fn searched(rel: &str, abs: &Path, a: &Across, cap: usize) -> Option<Value> {
    match grep_file(abs, a.re, if a.want_lines { a.max } else { 0 }, cap) {
        Ok((count, lines)) if count > 0 => {
            let mut f = json!({ "path": rel, "count": count });
            if a.want_lines {
                f["lines"] = json!(lines);
            }
            Some(f)
        }
        Ok(_) => None,
        Err(e) => {
            eprintln!("files: could not search {rel}: {e}");
            None
        }
    }
}

/// The files of a search made by Files' own walk, what it skipped, and whether it stopped at
/// `until` before the end.
fn by_walk(ws: &Workspace, limits: &Limits, a: &Across, cap: usize, until: Option<Instant>) -> (Vec<Value>, Value, bool) {
    let dir = if a.scope.dir == "." { "" } else { a.scope.dir };
    let mut files: Vec<Value> = Vec::new();
    let mut binary = Vec::new();
    let mut cut = false;
    // Each file is searched as the walk finds it: a search cut at `until` answers what it found.
    let walked = walk_each(ws, limits, dir, a.scope.glob, until, &mut |rel, abs| {
        if until.is_some_and(|t| Instant::now() >= t) {
            cut = true;
            return;
        }
        if is_text(rel, abs, &mut binary) {
            files.extend(searched(rel, abs, a, cap));
        }
    });
    let partial = walked.partial || cut;
    // The walk's order is not the order of whole paths (`a-b/x` before `a/x`).
    files.sort_by(|x, y| x["path"].as_str().cmp(&y["path"].as_str()));
    binary.sort();
    let note = "excluded and binary name what was skipped; gitignored counts the entries .gitignore left out".to_owned();
    let skipped = skipped(Some(listed(walked.excluded, 20)), Some(listed(binary, 20)), Some(walked.gitignored), note);
    (files, skipped, partial)
}

/// The failure of a search whose rg run passed its time, or found more than the runner passes back.
fn too_long(why: &str) -> String {
    let what = if why == rg::TIMED_OUT {
        "the search took too long"
    } else {
        "the search found too much"
    };
    format!("{why}: {what}; narrow it with path (a folder or a glob)")
}

/// What a search across files skipped, one shape whoever searched (wiki: files.search, "Counts
/// first"): `{ excluded, binary, gitignored, note }`. `excluded` and `binary` list entries and
/// `gitignored` counts them when Files walked; each is `null` when rg searched, which skips them
/// without naming them, and `note` says which.
fn skipped(excluded: Option<Value>, binary: Option<Value>, gitignored: Option<usize>, note: String) -> Value {
    json!({ "excluded": excluded, "binary": binary, "gitignored": gitignored, "note": note })
}

/// Keeps the entries that fit in `cap` bytes; answers how many were dropped.
fn bound(items: &mut Vec<Value>, cap: usize) -> usize {
    let mut used = 0;
    let keep = items
        .iter()
        .take_while(|v| {
            used += v.to_string().len() + 1;
            used <= cap
        })
        .count();
    let dropped = items.len() - keep;
    items.truncate(keep);
    dropped
}

/// `names`: files whose path relative to the workspace matches the query.
fn by_names(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, scope: &Scope, re: &Regex) -> Result<Value, String> {
    let mut partial = false;
    let (all, by) = match rg::files(programs, limits, scope) {
        Ok(f) => (f, "rg".to_owned()),
        Err(why) if rg::is_final(&why) => return Err(too_long(&why)),
        Err(why) => {
            eprintln!("files: listing without rg ({why})");
            let dir = if scope.dir == "." { "" } else { scope.dir };
            let w = walk(ws, limits, dir, scope.glob, programs.deadline());
            partial = w.partial;
            (w.files.into_iter().map(|(r, _)| r).collect(), format!("files (without rg: {why})"))
        }
    };
    let mut files: Vec<Value> = all.into_iter().filter(|p| re.is_match(p)).map(Value::String).collect();
    let count = files.len();
    let more = bound(&mut files, limits.max_read_len());
    let mut answer = json!({ "files": files, "count": count, "searchedWith": by });
    if count == 0 {
        answer["note"] = json!("0 files");
    }
    if more > 0 {
        answer["moreFiles"] = json!(more);
    }
    if partial {
        mark_partial(&mut answer);
    }
    Ok(answer)
}
