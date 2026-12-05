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
use crate::limits::Limits;
use crate::read::{Answer, binary_answer};
use crate::rg::{self, Programs, Query, Scope};
use crate::walk::walk;
use crate::workspace::{Target, Unit, Workspace, clip, head, io_error, is_binary, line_text, opt_usize, scan};
use papote_plugin_sdk::Args;
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::Path;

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

pub fn search(ws: &Workspace, limits: &Limits, programs: &mut dyn Programs, args: &Args) -> Answer {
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
    let max = opt_usize(args, "maxMatches", 1)?.unwrap_or(limits.search_max_matches);
    let context = opt_usize(args, "context", 0)?.unwrap_or(limits.search_context);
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
        return one_file(&dir.abs, &dir.rel, &re, context, max, limits);
    }
    if !names && pattern.is_empty() {
        return Err("query is empty".into());
    }
    let scope = Scope {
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
    Ok(found.to_string())
}

/// The lines a one-file search answers: each match with the lines of context round it.
struct Collector {
    cap: usize,
    context: usize,
    max: usize,
    matches: Vec<Value>,
    /// The lines just before the next match, kept while they may be its leading context.
    before: VecDeque<(usize, String)>,
    total: usize,
    shown: usize,
    /// Lines of trailing context still owed after the last match.
    after: usize,
    last: usize,
}

impl Collector {
    fn new(cap: usize, context: usize, max: usize) -> Self {
        Self {
            cap,
            context,
            max,
            matches: Vec::new(),
            before: VecDeque::new(),
            total: 0,
            shown: 0,
            after: 0,
            last: 0,
        }
    }

    fn entry(&self, n: usize, text: &str, hit: bool) -> Value {
        let mut e = json!({ "line": n, "text": clip(text, self.cap, Unit::Bytes) });
        if hit && self.context > 0 {
            e["match"] = json!(true);
        }
        e
    }

    /// Takes line `n`: a match is kept with its leading context, a line after one while context is
    /// owed, any other is remembered as possible leading context.
    fn take(&mut self, n: usize, text: String, hit: bool) {
        self.total += usize::from(hit);
        if hit && self.shown < self.max {
            self.shown += 1;
            for (ln, t) in std::mem::take(&mut self.before) {
                if ln > self.last {
                    self.matches.push(json!({ "line": ln, "text": clip(&t, self.cap, Unit::Bytes) }));
                }
            }
            self.matches.push(self.entry(n, &text, true));
            self.last = n;
            self.after = self.context;
        } else if self.after > 0 {
            // A match past `maxMatches` inside the trailing context is sent all the same: it
            // counts as shown, so `more` stays what was not returned.
            self.shown += usize::from(hit);
            self.matches.push(self.entry(n, &text, hit));
            self.last = n;
            self.after -= 1;
        } else if self.context > 0 {
            self.before.push_back((n, text));
            if self.before.len() > self.context {
                self.before.pop_front();
            }
        }
    }
}

/// Decision 17: the matching lines of one file.
fn one_file(abs: &Path, rel: &str, re: &Regex, context: usize, max: usize, limits: &Limits) -> Answer {
    let first = head(abs).map_err(|e| io_error(rel, &e))?;
    if is_binary(&first) {
        let size = std::fs::metadata(abs).map(|m| m.len()).unwrap_or(0);
        return binary_answer(abs, rel, &first, size);
    }
    let mut found = Collector::new(limits.line_cap(max), context, max);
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
    Ok(answer.to_string())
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
    let (mut files, skipped, by) = match with_rg(limits, programs, a, cap) {
        Ok((files, skipped)) => (files, skipped, "rg".to_owned()),
        Err(why) if why == rg::TIMED_OUT => return Err(too_long(&why)),
        Err(why) => {
            eprintln!("files: searching without rg ({why})");
            let (files, skipped) = by_walk(ws, limits, a, cap);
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
    Ok(answer)
}

/// The files of a search made by rg, and what it skipped.
fn with_rg(limits: &Limits, programs: &mut dyn Programs, a: &Across, cap: usize) -> Result<(Vec<Value>, Value), String> {
    let counts = rg::counts(programs, limits, &a.scope, a.q)?;
    let lines = if a.want_lines {
        rg::lines(programs, limits, &a.scope, a.q, a.max)?
    } else {
        Vec::new()
    };
    let files: Vec<Value> = counts
        .into_iter()
        .map(|(path, count)| {
            let mut f = json!({ "path": path, "count": count });
            if a.want_lines {
                let mine: Vec<Value> = lines
                    .iter()
                    .filter(|(p, _, _)| *p == path)
                    .map(|(_, n, t)| json!({ "line": n, "text": clip(t, cap, Unit::Bytes) }))
                    .collect();
                f["lines"] = json!(mine);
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

/// The files of a search made by Files' own walk, and what it skipped.
fn by_walk(ws: &Workspace, limits: &Limits, a: &Across, cap: usize) -> (Vec<Value>, Value) {
    let dir = if a.scope.dir == "." { "" } else { a.scope.dir };
    let walked = walk(ws, limits, dir, a.scope.glob);
    let mut files = Vec::new();
    let mut binary = Vec::new();
    for (rel, abs) in &walked.files {
        match head(abs) {
            Ok(h) if is_binary(&h) => {
                binary.push(rel.clone());
                continue;
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!("files: could not read {rel}: {e}");
                continue;
            }
        }
        if let Ok((count, lines)) = grep_file(abs, a.re, if a.want_lines { a.max } else { 0 }, cap)
            && count > 0
        {
            let mut f = json!({ "path": rel, "count": count });
            if a.want_lines {
                f["lines"] = json!(lines);
            }
            files.push(f);
        }
    }
    let note = "excluded and binary name what was skipped; gitignored counts the entries .gitignore left out".to_owned();
    let skipped = skipped(Some(listed(walked.excluded, 20)), Some(listed(binary, 20)), Some(walked.gitignored), note);
    (files, skipped)
}

/// The failure of a search whose rg run passed its time.
fn too_long(why: &str) -> String {
    format!("{why}: the search took too long; narrow it with path (a folder or a glob)")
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
    let (all, by) = match rg::files(programs, limits, scope) {
        Ok(f) => (f, "rg".to_owned()),
        Err(why) if why == rg::TIMED_OUT => return Err(too_long(&why)),
        Err(why) => {
            eprintln!("files: listing without rg ({why})");
            let dir = if scope.dir == "." { "" } else { scope.dir };
            let w = walk(ws, limits, dir, scope.glob);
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
    Ok(answer)
}
