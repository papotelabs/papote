//! `read` (wiki: Files plugin › files.read): the whole file under `maxReadKB`, a line range,
//! or an outline; every answer carries the file's version (decision 16).
//!
//! STOPGAP (slice F1, c): the core drops image blocks from a tool result (piece 2), so a PNG,
//! JPEG, GIF or WebP answers `binary: true` like any binary file (decision 5's image block
//! waits). Not in F1: "unchanged since step <n>" (needs the step, piece 1): `force` is
//! accepted and every read answers the text.
//!
//! A range, the refusal of a whole file over `maxReadKB` and a binary file's answer take the
//! version and the line count from the kept index ([`crate::index`]) while the file's size and
//! modification time hold, so a range of a huge file reads only its lines, not all of it.

use crate::index::{self, Stamp};
use crate::kind::{Outline, kind_of};
use crate::limits::Limits;
use crate::workspace::{LINE_MAX, Unit, Workspace, binary_type, clip, head, human_size, io_error, is_binary, line_text, opt_usize, read_line, scan};
use papote_plugin_sdk::Args;
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::path::Path;

/// A tool's text answer, or its failure (`isError`).
pub type Answer = Result<String, String>;

pub fn read(ws: &Workspace, limits: &Limits, args: &Args) -> Answer {
    args.only_for(&["path", "outline", "from", "to", "force"], "this tool")?;
    let t = ws.resolve(args.string("path")?)?;
    let rel = t.rel.as_str();
    let outline = args.flag("outline")?;
    args.flag("force")?;
    let from = opt_usize(args, "from", 1)?;
    let to = opt_usize(args, "to", 1)?;
    if outline && (from.is_some() || to.is_some()) {
        return Err("outline and from/to go apart: ask one or the other".into());
    }
    let meta = std::fs::metadata(&t.abs).map_err(|e| io_error(rel, &e))?;
    if meta.is_dir() {
        return Err(format!("{rel} is a folder: list it with files.search, names: true, path: \"{rel}\""));
    }
    let first = head(&t.abs).map_err(|e| io_error(rel, &e))?;
    if is_binary(&first) {
        return binary_answer(&t.abs, rel, &first, meta.len());
    }
    if outline {
        return outline_answer(&t.abs, rel, meta.len(), limits);
    }
    if from.is_none() && to.is_none() {
        if meta.len() > limits.max_read_bytes() {
            let (version, lines) = kept_version(&t.abs).map_err(|e| io_error(rel, &e))?;
            return Err(json!({
                "path": rel, "size": human_size(meta.len()), "lines": lines,
                "tooLarge": format!("over maxReadKB {}", limits.max_read_kb),
                "hint": "read a line range, or files.search in it",
                "version": version,
            })
            .to_string());
        }
        return range_answer(&t.abs, rel, 1, usize::MAX, limits);
    }
    let from = from.unwrap_or(1);
    let to = to.unwrap_or(usize::MAX);
    if to < from {
        return Err(format!("from {from} is after to {to}"));
    }
    range_answer(&t.abs, rel, from, to, limits)
}

/// Decisions 5 and 6: never bytes, the type, size and version.
pub fn binary_answer(abs: &Path, rel: &str, first: &[u8], size: u64) -> Answer {
    binary_value(abs, rel, first, size).map(|v| v.to_string())
}

/// [`binary_answer`] as JSON.
pub fn binary_value(abs: &Path, rel: &str, first: &[u8], size: u64) -> Result<Value, String> {
    let (version, _) = kept_version(abs).map_err(|e| io_error(rel, &e))?;
    Ok(json!({
        "path": rel, "binary": true, "type": binary_type(first, abs),
        "size": human_size(size), "version": version,
    }))
}

/// The version and the line count of a file, from the kept index (read again when the file's
/// size or modification time changed).
fn kept_version(abs: &Path) -> std::io::Result<(String, usize)> {
    let i = index::index(abs)?;
    Ok((i.version.clone(), i.raw_lines))
}

/// The numbered lines of a range, as they are read.
#[derive(Default)]
struct Lines {
    body: String,
    shown: usize,
    last: usize,
    cut: bool,
    latin1: bool,
    /// The first line of the range, cut to the cap because it alone passes it.
    long: Option<usize>,
}

impl Lines {
    /// Takes line `n` (`from` being the first wanted); answers whether it wants more. The first
    /// line is always kept, cut to `cap` when it alone passes it (a minified file's one line).
    fn take(&mut self, n: usize, raw: &[u8], from: usize, cap: usize) -> bool {
        let (text, utf8) = line_text(raw);
        self.latin1 |= !utf8;
        if self.shown + text.len() > cap && self.last >= from {
            self.cut = true;
            return false;
        }
        let text = if text.len() > cap {
            self.long = Some(n);
            clip(&text, cap, Unit::Bytes)
        } else {
            text
        };
        self.shown += text.len() + 1;
        self.body.push_str(&format!("{n}\t{text}\n"));
        self.last = n;
        true
    }
}

/// Lines `from..=to` read from the kept index's nearest offset, with the version and the line
/// count; `None` when the file changed while it was read (the caller then reads it all).
fn ranged(abs: &Path, from: usize, to: usize, cap: usize) -> std::io::Result<Option<(String, usize, Lines)>> {
    let idx = index::index(abs)?;
    let mut got = Lines::default();
    let (mut n, mut reader) = index::reader_at(abs, &idx, from)?;
    let mut buf = Vec::new();
    while n <= to {
        if read_line(&mut reader, &mut buf, LINE_MAX, |_| {})?.0 == 0 || !got.take(n, &buf, from, cap) {
            break;
        }
        n += 1;
    }
    Ok((Stamp::of(abs)? == idx.stamp).then(|| (idx.version.clone(), idx.raw_lines, got)))
}

/// Lines `from..=to`, numbered, cut when the answer would pass `maxReadKB` (STOPGAP d).
fn range_answer(abs: &Path, rel: &str, from: usize, to: usize, limits: &Limits) -> Answer {
    let cap = limits.max_read_len();
    let (version, lines, got) = range_lines(abs, from, to, cap).map_err(|e| io_error(rel, &e))?;
    let Lines {
        body, last, cut, latin1, long, ..
    } = got;
    if lines == 0 {
        return Ok(format!("{rel} · empty file · version {version}"));
    }
    if from > lines {
        return Err(format!("range outside the file: it has {lines} lines"));
    }
    let whole = from == 1 && last == lines;
    let mut out = if whole {
        format!("{rel} · {lines} line{} · version {version}\n", if lines == 1 { "" } else { "s" })
    } else {
        format!("{rel} · lines {from}-{last} of {lines} · version {version}\n")
    };
    if latin1 {
        out.push_str("(not UTF-8: shown as Latin-1, a guess)\n");
    }
    out.push_str(&body);
    if let Some(n) = long {
        out.push_str(&format!(
            "(line {n} alone passes maxReadKB {}: only its start is shown; files.search in it finds the rest)\n",
            limits.max_read_kb
        ));
    }
    if let Some(note) = tail_note(cut, last, to, lines, limits) {
        out.push_str(&note);
    }
    Ok(out)
}

/// The closing note of a range answer: where it was cut, or that the file ends before `to`.
fn tail_note(cut: bool, last: usize, to: usize, lines: usize, limits: &Limits) -> Option<String> {
    if cut {
        return Some(format!(
            "(cut after line {last}: the answer would pass maxReadKB {}; read from {})\n",
            limits.max_read_kb,
            last + 1
        ));
    }
    (to != usize::MAX && to > lines).then(|| format!("(the file ends at line {lines})\n"))
}

/// The version, line count and lines of a range: from the kept index when it serves, else by one
/// pass of the whole file.
fn range_lines(abs: &Path, from: usize, to: usize, cap: usize) -> std::io::Result<(String, usize, Lines)> {
    // The whole file is one pass of `scan`; any other range starts from the kept index, `to` given or not.
    if !(from == 1 && to == usize::MAX)
        && let Some(found) = ranged(abs, from, to, cap)?
    {
        return Ok(found);
    }
    let mut got = Lines::default();
    let (version, lines) = scan(abs, |n, raw| n < from || (n <= to && got.take(n, raw, from, cap)))?;
    Ok((version, lines, got))
}

const NOT_BLOCKS: [&str; 16] = [
    "}",
    ")",
    "]",
    "//",
    "/*",
    "*",
    "#",
    "--",
    "'",
    "\"",
    "@",
    "use ",
    "import ",
    "from ",
    "package ",
    "export * ",
];

/// A symbol of the outline: `(kind, name, from, depth)`.
fn symbol(style: Outline, line: &str, in_fence: &mut bool) -> Option<(&'static str, String, usize)> {
    match style {
        Outline::Headings => {
            if line.trim_start().starts_with("```") {
                *in_fence = !*in_fence;
                return None;
            }
            let hashes = line.chars().take_while(|&c| c == '#').count();
            let rest = &line[hashes..];
            (!*in_fence && (1..=6).contains(&hashes) && rest.starts_with(' ')).then(|| ("heading", rest.trim().to_owned(), hashes - 1))
        }
        Outline::Sections => line.starts_with('[').then(|| ("section", line.trim().to_owned(), 0)),
        Outline::Blocks => {
            let starts_block = !line.is_empty() && !line.starts_with(char::is_whitespace) && !NOT_BLOCKS.iter().any(|p| line.starts_with(p));
            starts_block.then(|| ("block", line.trim().chars().take(120).collect(), 0))
        }
    }
}

/// The symbol that was last opened ends at the last line with text so far, or at its own start.
fn close_last_symbol(symbols: &mut [Value], last_text: usize) {
    if let Some(prev) = symbols.last_mut() {
        prev["to"] = json!(last_text.max(prev["from"].as_u64().unwrap_or(0) as usize));
    }
}

/// The first symbols whose text fits in `cap` bytes.
fn symbols_within(symbols: &[Value], cap: usize) -> Vec<Value> {
    let mut used = 0;
    symbols
        .iter()
        .take_while(|s| {
            used += s.to_string().len() + 1;
            used <= cap
        })
        .cloned()
        .collect()
}

/// Headings, sections or top-level blocks; a file with none answers decision 14.
fn outline_answer(abs: &Path, rel: &str, size: u64, limits: &Limits) -> Answer {
    let style = kind_of(&abs.to_string_lossy()).outline;
    let mut symbols: Vec<Value> = Vec::new();
    let mut fence = false;
    let mut last_text = 0;
    let mut firsts: Vec<Value> = Vec::new();
    let mut lasts: VecDeque<Value> = VecDeque::new();
    // The ten lines shown share the answer's bound: a minified file's one line is cut.
    let line_cap = limits.line_cap(10);
    let (version, lines) = scan(abs, |n, raw| {
        let (text, _) = line_text(raw);
        if n <= 5 {
            firsts.push(json!({ "line": n, "text": clip(&text, line_cap, Unit::Bytes) }));
        }
        lasts.push_back(json!({ "line": n, "text": clip(&text, line_cap, Unit::Bytes) }));
        if lasts.len() > 5 {
            lasts.pop_front();
        }
        if let Some(style) = style
            && let Some((kind, name, depth)) = symbol(style, &text, &mut fence)
        {
            close_last_symbol(&mut symbols, last_text);
            symbols.push(json!({ "kind": kind, "name": name, "from": n, "to": n, "depth": depth }));
        }
        if !text.trim().is_empty() {
            last_text = n;
        }
        true
    })
    .map_err(|e| io_error(rel, &e))?;
    close_last_symbol(&mut symbols, last_text);
    if symbols.is_empty() {
        let lasts: Vec<Value> = lasts.into_iter().filter(|l| l["line"].as_u64().unwrap_or(0) > 5).collect();
        return Ok(json!({
            "path": rel, "lines": lines, "size": human_size(size), "version": version,
            "symbols": [], "first": firsts, "last": lasts,
        })
        .to_string());
    }
    let source = match style {
        Some(Outline::Headings) => "headings",
        Some(Outline::Sections) => "sections",
        _ => "top-level blocks (no plugin gives symbols yet)",
    };
    let kept = symbols_within(&symbols, limits.max_read_len());
    let mut answer = json!({ "path": rel, "lines": lines, "version": version, "source": source, "symbols": kept });
    if kept.len() < symbols.len() {
        answer["more"] = json!(symbols.len() - kept.len());
    }
    Ok(answer.to_string())
}
