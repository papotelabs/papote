//! Vitest's output read by Papote itself (wiki: Token savings › 1. Output compaction of
//! commands), recognised by what it prints, however it was started (`npm test`, `pnpm test`,
//! `node …/vitest.mjs`): the runs' counts, then each **distinct** error once with how many tests
//! share it. `rtk`'s filter names five failures and no message; the raw output of a passing run
//! is thousands of lines.
//!
//! The text is read once, colour codes already removed ([`super::ansi::strip`]). A run is a
//! ` RUN  v…` line and its summary (` Test Files  … Duration  …`); a saved output holds standard
//! output, then standard error, so the failure sections may come before the summary or after it.
//! What a test prints (`stdout | …` blocks) is not read. Counts come from the summary alone, and
//! whatever does not add up is a [`Read::Doubt`], shown not compacted: never a false pass.

use super::compact::clip_chars;
use super::vitest_block::{Block, fail_name};
use super::vitest_render::render;
use std::collections::{HashMap, HashSet, VecDeque};

/// What [`read`] made of an output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Read {
    /// No Vitest run in it: the caller goes on as without this module.
    NotVitest,
    /// A Vitest run that cannot be summed up safely, and why: shown not compacted.
    Doubt(String),
    /// The digest, in place of the output.
    Digest(String),
}

/// How large a digest may be: about `chars` characters and at most `lines` lines.
#[derive(Debug, Clone, Copy)]
pub struct Budget {
    /// Characters, about.
    pub chars: usize,
    /// Lines.
    pub lines: usize,
}

/// Reads `plain` (no colour codes) as Vitest output that ended with `exit_code`. `reader` names
/// what reads the full text by line (`papote.read_output out_3`), for the digest's pointers.
pub fn read(plain: &str, exit_code: Option<i32>, reader: &str, budget: Budget) -> Read {
    let Some(report) = parse(plain) else {
        return Read::NotVitest;
    };
    let doubt = |why: &str| Read::Doubt(format!("Vitest's {why}"));
    if report.broken {
        return doubt("output holds a run without its summary, or two summaries");
    }
    let failing = report.failing();
    if !failing && exit_code != Some(0) {
        return doubt("summary names no failure: what failed is elsewhere");
    }
    if failing && report.groups.is_empty() {
        return doubt("summary counts failures whose errors were not found");
    }
    Read::Digest(render(&report, failing, reader, budget))
}

/// The digest of a failing Vitest log for `papote.trim_log`; `None` for any other text.
pub(super) fn failures(plain: &str, reader: &str, budget: Budget) -> Option<String> {
    let report = parse(plain).filter(|r| !r.broken && r.failing() && !r.groups.is_empty())?;
    Some(render(&report, true, reader, budget))
}

/// The kinds of error, in the order they are listed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) enum Kind {
    Suite,
    Unhandled,
    Test,
}

/// One distinct error, as its first block showed it.
#[derive(Debug, Clone)]
pub(super) struct Group {
    pub kind: Kind,
    /// The tests (or suites) that share it: the `FAIL` lines above its blocks.
    pub count: usize,
    /// The first line of its message, and how many more lines the message has.
    pub message: String,
    pub more_lines: usize,
    /// `Expected:`/`Received:`, or the first changed lines of the diff, and how many more.
    pub detail: Vec<String>,
    pub more_detail: usize,
    /// One test that failed with it.
    pub example: String,
    /// The test files of its tests, the example's first.
    pub files: Vec<String>,
    /// `file:line:col` of the first stack frame.
    pub place: Option<String>,
    /// The line of the text where its first block starts.
    pub line: usize,
    /// Blocks were joined whose messages differ in an address, a local port or a duration.
    pub varies: bool,
}

/// `N failed | N passed | N skipped (N)` of a summary line.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub failed: usize,
    pub passed: usize,
    pub skipped: usize,
    pub total: usize,
}

/// One run: its header and its summary.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Run {
    /// `v5.1.2 /folder`.
    pub header: String,
    pub files: Counts,
    pub tests: Counts,
    /// Unhandled errors.
    pub errors: usize,
    pub duration: String,
}

/// The first and last lines of the text outside the runs, with their numbers.
#[derive(Debug, Default)]
pub(super) struct Kept {
    pub head: Vec<(usize, String)>,
    pub tail: VecDeque<(usize, String)>,
    pub total: usize,
    blank: bool,
}

/// Lines kept at each end of the text outside the runs.
const KEEP: usize = 12;
/// Distinct errors kept with their text; past it they are only counted.
const MAX_GROUPS: usize = 2_000;

impl Kept {
    fn push(&mut self, n: usize, line: &str) {
        let line = line.trim_end();
        if line.is_empty() && (self.blank || self.total == 0) {
            return;
        }
        self.blank = line.is_empty();
        self.total += 1;
        let item = (n, clip_chars(line, 200));
        if self.head.len() < KEEP {
            self.head.push(item);
        } else {
            if self.tail.len() == KEEP {
                self.tail.pop_front();
            }
            self.tail.push_back(item);
        }
    }
}

/// Everything read from one text.
#[derive(Debug, Default)]
pub(super) struct Report {
    pub runs: Vec<Run>,
    /// A header without its summary, or a summary without its header.
    pub broken: bool,
    pub groups: Vec<Group>,
    /// `FAIL` lines and unhandled errors found, by [`Kind`].
    pub found: [usize; 3],
    /// Distinct errors past [`MAX_GROUPS`] and their tests.
    pub unlisted: (usize, usize),
    /// Every test file with a failure, those of the errors past [`MAX_GROUPS`] too.
    pub files: HashSet<String>,
    /// Where the first failure section starts.
    pub failures_at: Option<usize>,
    /// The text before the first run, and after it outside the runs.
    pub pre: Kept,
    pub post: Kept,
}

impl Report {
    fn failing(&self) -> bool {
        self.runs
            .iter()
            .any(|r| r.files.failed + r.tests.failed + r.errors > 0)
    }
}

/// `3 failed | 1 passed | 2 skipped (6)`, or `no tests`.
fn counts(text: &str) -> Counts {
    let mut c = Counts::default();
    let (parts, total) = text.rsplit_once('(').unwrap_or((text, ""));
    c.total = number(total);
    for part in parts.split('|') {
        let n = number(part);
        match part.split_whitespace().nth(1) {
            Some("failed") => c.failed = n,
            Some("passed") => c.passed = n,
            Some("skipped" | "todo") => c.skipped += n,
            _ => {}
        }
    }
    c
}

/// The number `text` starts with, 0 without one.
fn number(text: &str) -> usize {
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().unwrap_or(0)
}

/// A summary line's value: `Tests  3 passed (3)` gives `3 passed (3)` for `Tests`.
fn value<'a>(t: &'a str, label: &str) -> Option<&'a str> {
    Some(t.strip_prefix(label)?.strip_prefix("  ")?.trim())
}

/// A table's rule: `-----|-----`.
fn is_rule(t: &str) -> bool {
    t.len() >= 3 && t.bytes().all(|c| c == b'-' || c == b'|')
}

#[derive(Default)]
struct Parser {
    report: Report,
    seen_run: bool,
    /// The header of a run whose summary has not come yet.
    open_run: Option<String>,
    /// A summary being read, from its `Test Files` line.
    pending: Option<Run>,
    console: bool,
    section: Option<Kind>,
    block: Option<Block>,
    index: HashMap<u64, usize>,
    /// Inside a coverage table: the rows left out so far.
    coverage: Option<usize>,
}

impl Parser {
    fn line(&mut self, n: usize, raw: &str) {
        let t = raw.trim();
        if let Some(mut run) = self.pending.take() {
            if let Some(v) = value(t, "Duration") {
                run.duration = v.split(" (").next().unwrap_or(v).to_owned();
                match self.open_run.take() {
                    Some(header) => self.report.runs.push(Run { header, ..run }),
                    None => self.report.broken = true,
                }
                return;
            }
            let known = value(t, "Start at").or(value(t, "Type Errors")).is_some();
            if let Some(v) = value(t, "Tests") {
                run.tests = counts(v);
            } else if let Some(v) = value(t, "Errors") {
                run.errors = number(v);
            } else if !known {
                // Not a summary after all: this line is read as any other.
                return self.line(n, raw);
            }
            self.pending = Some(run);
            return;
        }
        if self.console {
            self.console = !t.is_empty();
        } else if t.starts_with("stdout | ") || t.starts_with("stderr | ") {
            self.console = true;
        } else if let Some(version) = t
            .strip_prefix("RUN  v")
            .filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
        {
            self.report.broken |= self.open_run.is_some();
            self.open_run = Some(clip_chars(&format!("v{version}"), 160));
            self.seen_run = true;
        } else if let Some(v) = value(t, "Test Files") {
            self.pending = Some(Run {
                files: counts(v),
                ..Run::default()
            });
        } else if t.starts_with('⎯') && t.ends_with('⎯') {
            self.banner(n, t.trim_matches('⎯').trim());
        } else if !self.in_section(n, raw) && self.open_run.is_none() {
            self.outside(n, t, raw);
        }
    }

    /// A line of `⎯`: a section's title, the rule between two blocks, or a section's end.
    fn banner(&mut self, n: usize, title: &str) {
        self.end_block();
        if title.is_empty() {
            self.section = None;
            return;
        }
        if title.starts_with('[') {
            return;
        }
        self.report.failures_at.get_or_insert(n);
        self.section = Some(if title.starts_with("Failed Suites") {
            Kind::Suite
        } else if title.starts_with("Failed Tests") {
            Kind::Test
        } else {
            if title != "Unhandled Errors" {
                self.block = Some(Block::new(Kind::Unhandled, n, title));
            }
            Kind::Unhandled
        });
    }

    /// Whether the line belongs to a failure section, whose blocks it feeds.
    fn in_section(&mut self, n: usize, raw: &str) -> bool {
        let Some(kind) = self.section else {
            return false;
        };
        if let Some(block) = &mut self.block {
            block.line(raw);
        } else if kind != Kind::Unhandled && !raw.trim().is_empty() {
            let Some(name) = fail_name(raw) else {
                self.section = None;
                return false;
            };
            self.block = Some(Block::new(kind, n, name));
        }
        true
    }

    /// A line outside the runs: kept, a coverage table cut to its header and `All files` row.
    fn outside(&mut self, n: usize, t: &str, raw: &str) {
        let kept = if self.seen_run {
            &mut self.report.post
        } else {
            &mut self.report.pre
        };
        if let Some(left) = &mut self.coverage {
            if t.contains('|') {
                if t.starts_with("All files") {
                    kept.push(n, &squeeze(t));
                } else if !is_rule(t) {
                    *left += 1;
                }
                return;
            }
            if let Some(left) = self.coverage.take().filter(|left| *left > 0) {
                kept.push(n, &format!("[… {left} coverage rows left out]"));
            }
        }
        if t.contains("% Stmts") && t.contains('|') {
            self.coverage = Some(0);
            kept.push(n, &squeeze(t));
        } else if !is_rule(t) {
            kept.push(n, raw);
        }
    }

    fn end_block(&mut self) {
        let Some(block) = self.block.take() else {
            return;
        };
        let report = &mut self.report;
        let (group, key) = block.end();
        report.found[group.kind as usize] += group.count;
        report.files.extend(group.files.iter().cloned());
        match self.index.get(&key) {
            Some(&at) => {
                let first = &mut report.groups[at];
                first.count += group.count;
                group.files.iter().for_each(|file| first.add_file(file));
                first.varies |= first.message != group.message;
            }
            None if report.groups.len() < MAX_GROUPS => {
                self.index.insert(key, report.groups.len());
                report.groups.push(group);
            }
            None => {
                report.unlisted.0 += 1;
                report.unlisted.1 += group.count;
            }
        }
    }
}

/// `t` with each run of spaces made one: a table row without its padding.
fn squeeze(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Reads `plain` in one pass; `None` when it holds no ` RUN  v…` line outside what tests print.
pub(super) fn parse(plain: &str) -> Option<Report> {
    let mut parser = Parser::default();
    let mut last = 0;
    for (i, line) in plain.lines().enumerate() {
        last = i + 1;
        parser.line(last, line);
    }
    parser.end_block();
    if let Some(left) = parser.coverage.take().filter(|left| *left > 0) {
        let note = format!("[… {left} coverage rows left out]");
        parser.report.post.push(last, &note);
    }
    parser.report.broken |= parser.open_run.is_some();
    parser
        .report
        .groups
        .sort_by_key(|g| (g.kind, usize::MAX - g.count, g.line));
    parser.seen_run.then_some(parser.report)
}
