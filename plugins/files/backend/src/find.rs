//! `editor.find { path, version, query, options, cursor? }`: the find bar over a file in the
//! editor's window mode, searching the whole file on disk (wiki: Code editor widget, `.find` and
//! "As built: stage E2"; Files plugin › Find in one file, decision 17).
//!
//! The answer is a slice of the scan, `{ version, matches: [{ line, from, to }], done, cursor?,
//! scanned }`: at most [`SLICE_MATCHES`] matches or about [`SLICE_TIME`] of work, the shell
//! asking again with `cursor` until `done`, so a scan never holds the plugin (whose calls are
//! serialised) for long. Lines are numbered as `editor.read` numbers them (1-based, the BOM left
//! out of the first, a `\r\n` ending not part of the line, a non-UTF-8 line read as Latin-1);
//! `from` and `to` are columns in UTF-16 units of that line's text, as CodeMirror counts.
//!
//! Matches follow CodeMirror's search, which the buffer's bar uses: a plain query has `\n`, `\r`,
//! `\t` and `\\` unquoted and matches case-insensitively by default; a regular expression is
//! read as JavaScript's ([`crate::jsregex`]); "whole word" keeps a match whose ends are not
//! inside a word (a word character being a letter, a digit or `_`); an empty match counts, but
//! not one at the end of the match before it. A match is within one line.
//!
//! Errors, as the contract names them: `changed` when the file's version is not `version` any
//! more — answered as a result carrying the file's version now, `matches` empty and `done`,
//! which the shell already treats as a change (it opens the file again), because an error's own
//! code does not reach the shell today (the host keeps a numeric code and the message only).
//! `bad-query: …`, as the message's prefix for the same reason, for an expression Rust cannot
//! compile.

use crate::index::{self, Index, Stamp};
use crate::jsregex;
use crate::workspace::{LINE_MAX, Workspace, head, io_error, is_binary, line_text, read_line};
use papote_plugin_sdk::Args;
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};
use std::path::Path;
use std::time::{Duration, Instant};

/// Matches in one answer at most.
pub const SLICE_MATCHES: usize = 500;

/// Work in one answer, about: checked between lines.
pub const SLICE_TIME: Duration = Duration::from_millis(200);

const BOM: &[u8] = b"\xef\xbb\xbf";

/// The find bar's options, as `FindOptions` in packages/plugin/src/editor.ts.
#[derive(Debug, Clone, Copy, Default)]
pub struct Options {
    pub case_sensitive: bool,
    pub whole_word: bool,
    pub regexp: bool,
}

impl Options {
    fn read(v: &Value) -> Result<Options, String> {
        let Some(map) = v.as_object() else {
            return if v.is_null() {
                Ok(Options::default())
            } else {
                Err("options must be an object".into())
            };
        };
        let flag = |key: &str| match map.get(key) {
            None | Some(Value::Null) => Ok(false),
            Some(Value::Bool(b)) => Ok(*b),
            Some(_) => Err(format!("options.{key} must be true or false")),
        };
        Ok(Options {
            case_sensitive: flag("caseSensitive")?,
            whole_word: flag("wholeWord")?,
            regexp: flag("regexp")?,
        })
    }
}

/// A compiled query.
pub struct Finder {
    re: Regex,
    regexp: bool,
    whole_word: bool,
}

/// CodeMirror's unquoting of a plain query: `\n`, `\r`, `\t` and `\\`.
fn unquote(q: &str) -> String {
    let mut out = String::with_capacity(q.len());
    let mut chars = q.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.clone().next() {
            Some(e @ ('n' | 'r' | 't' | '\\')) => {
                chars.next();
                out.push(match e {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    _ => '\\',
                });
            }
            _ => out.push('\\'),
        }
    }
    out
}

impl Finder {
    /// The query compiled, or `bad-query: <why>`.
    pub fn new(query: &str, options: Options) -> Result<Finder, String> {
        let pattern = if options.regexp {
            jsregex::translate(query).map_err(|why| format!("bad-query: {why}"))?
        } else {
            regex::escape(&unquote(query))
        };
        let re = RegexBuilder::new(&pattern)
            .case_insensitive(!options.case_sensitive)
            .build()
            .map_err(|e| format!("bad-query: {e}"))?;
        Ok(Finder {
            re,
            regexp: options.regexp,
            whole_word: options.whole_word,
        })
    }

    /// The matches in one line's text, as UTF-16 columns.
    pub fn line(&self, text: &str) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        let mut pos = 0;
        let mut last_end: Option<usize> = None;
        while pos <= text.len() {
            let Some(m) = self.re.find_at(text, pos) else { break };
            let (from, to) = (m.start(), m.end());
            let empty = from == to;
            let fresh = !empty || last_end.is_none_or(|e| from > e);
            let accepted = fresh && (!self.whole_word || empty || word_bounded(text, from, to));
            // CodeMirror's regex cursor goes on after the match, accepted or not; its string
            // cursor, from the next character when one is refused.
            pos = if empty || (!accepted && !self.regexp) { next_char(text, from) } else { to };
            if accepted {
                found.push((from, to));
                last_end = Some(to);
            }
        }
        utf16_columns(text, found)
    }
}

fn is_word(c: char) -> bool {
    c.is_alphabetic() || c.is_numeric() || c == '_'
}

/// CodeMirror's whole-word test: each end of the match is not inside a word.
fn word_bounded(text: &str, from: usize, to: usize) -> bool {
    let word_at = |s: &str| s.chars().next().is_some_and(is_word);
    let word_before = |s: &str| s.chars().next_back().is_some_and(is_word);
    let (before, inside, after) = (&text[..from], &text[from..to], &text[to..]);
    (!word_before(before) || !word_at(inside)) && (!word_at(after) || !word_before(inside))
}

/// The byte after the character at `at`; past the end when `at` is the end.
fn next_char(text: &str, at: usize) -> usize {
    text[at..].chars().next().map_or(text.len() + 1, |c| at + c.len_utf8())
}

/// Byte ranges, in order and not overlapping, on character boundaries, as UTF-16 columns.
pub(crate) fn utf16_columns(text: &str, ranges: Vec<(usize, usize)>) -> Vec<(usize, usize)> {
    let (mut byte, mut col) = (0, 0);
    let mut to_col = |at: usize| {
        col += text[byte..at].encode_utf16().count();
        byte = at;
        col
    };
    ranges.into_iter().map(|(from, to)| (to_col(from), to_col(to))).collect()
}

/// Where a scan goes on: the next line, where it starts, and the matches of it already sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub line: usize,
    pub offset: u64,
    pub skip: usize,
}

impl Cursor {
    const START: Cursor = Cursor { line: 1, offset: 0, skip: 0 };

    fn encode(&self) -> String {
        format!("{}:{}:{}", self.line, self.offset, self.skip)
    }

    fn decode(s: &str) -> Result<Cursor, String> {
        let bad = || format!("bad cursor {s:?}: start the find again");
        let parts: Vec<&str> = s.split(':').collect();
        let [line, offset, skip] = parts[..] else { return Err(bad()) };
        let cursor = Cursor {
            line: line.parse().map_err(|_| bad())?,
            offset: offset.parse().map_err(|_| bad())?,
            skip: skip.parse().map_err(|_| bad())?,
        };
        if cursor.line == 0 { Err(bad()) } else { Ok(cursor) }
    }
}

/// One slice of a scan.
#[derive(Debug)]
pub struct Slice {
    /// `(line, from, to)`.
    pub matches: Vec<(usize, usize, usize)>,
    /// `None` once the whole file is scanned.
    pub next: Option<Cursor>,
    /// Lines scanned so far, this slice's included.
    pub scanned: usize,
}

/// Scans from `at` until the file ends, `max` matches are found or `budget` is spent.
pub fn scan_slice(path: &Path, index: &Index, finder: &Finder, at: Cursor, max: usize, budget: Duration) -> std::io::Result<Slice> {
    let started = Instant::now();
    let mut file = std::fs::File::open(path)?;
    std::io::Seek::seek(&mut file, std::io::SeekFrom::Start(at.offset))?;
    let mut reader = std::io::BufReader::with_capacity(64 * 1024, file);
    let (mut line, mut offset, mut skip) = (at.line, at.offset, at.skip);
    let mut matches = Vec::new();
    let mut raw = Vec::new();
    let lines = index.lines();
    loop {
        if line > lines {
            return Ok(Slice {
                matches,
                next: None,
                scanned: lines,
            });
        }
        if matches.len() >= max || (line > at.line && started.elapsed() >= budget) {
            return Ok(Slice {
                matches,
                next: Some(Cursor { line, offset, skip }),
                scanned: line - 1,
            });
        }
        // A line past LINE_MAX is searched in its first LINE_MAX bytes only.
        let (read, _) = read_line(&mut reader, &mut raw, LINE_MAX, |_| {})?;
        // Past the last break: the empty line the editor counts after it.
        let bytes = if line == 1 { raw.strip_prefix(BOM).unwrap_or(&raw) } else { &raw[..] };
        let (text, _) = line_text(bytes);
        let found = finder.line(&text);
        let room = max - matches.len();
        let rest = found.len().saturating_sub(skip);
        matches.extend(found.iter().skip(skip).take(room).map(|&(from, to)| (line, from, to)));
        if rest > room {
            skip += room;
            continue;
        }
        if read == 0 && line == lines {
            return Ok(Slice {
                matches,
                next: None,
                scanned: lines,
            });
        }
        line += 1;
        offset += read as u64;
        skip = 0;
    }
}

/// `editor.find`: one slice of the scan, as the module says.
pub fn find(ws: &Workspace, params: &Value) -> Result<Value, String> {
    let args = Args::new(params);
    args.only_for(&["path", "version", "query", "options", "cursor"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    let rel = t.rel.as_str();
    let version = args.string("version")?;
    let query = args.string("query")?;
    let options = Options::read(params.get("options").unwrap_or(&Value::Null))?;
    let at = match args.opt_string("cursor")? {
        Some(c) => Cursor::decode(c)?,
        None => Cursor::START,
    };
    let finder = Finder::new(query, options)?;
    let found = index::index(&t.abs).map_err(|e| io_error(rel, &e))?;
    let changed = |now: &str| json!({ "version": now, "matches": [], "done": true, "scanned": 0 });
    // A file that is binary now is another file than the one the editor opened: a change, as any.
    if is_binary(&head(&t.abs).map_err(|e| io_error(rel, &e))?) || found.version != version {
        return Ok(changed(&found.version));
    }
    if query.is_empty() {
        return Ok(json!({ "version": version, "matches": [], "done": true, "scanned": found.lines() }));
    }
    let slice = scan_slice(&t.abs, &found, &finder, at, SLICE_MATCHES, SLICE_TIME).map_err(|e| io_error(rel, &e))?;
    if Stamp::of(&t.abs).map_err(|e| io_error(rel, &e))? != found.stamp {
        let now = index::index(&t.abs).map_err(|e| io_error(rel, &e))?;
        if now.version != version {
            return Ok(changed(&now.version));
        }
    }
    let matches: Vec<Value> = slice
        .matches
        .iter()
        .map(|&(line, from, to)| json!({ "line": line, "from": from, "to": to }))
        .collect();
    let mut answer = json!({ "version": version, "matches": matches, "done": slice.next.is_none(), "scanned": slice.scanned });
    if let Some(next) = slice.next {
        answer["cursor"] = json!(next.encode());
    }
    Ok(answer)
}
