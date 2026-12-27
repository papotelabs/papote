//! `papote.trim_log` (wiki: Token savings › 2. Trimmed runs and logs): what failed in a large
//! log, cheaply. A failing Vitest log gives its digest ([`super::vitest`]). Any other log gives
//! its **failure lines** first (`FAIL`, `error[E…]`, `error TS…`, `error:`, `AssertionError`,
//! a panic, a traceback), then the lines that merely hold a word such as "error", which passing
//! tests print by the thousand. Identical lines are joined with their count, each line keeps
//! its number in the whole text, and colour codes are removed. Pure, one pass.

use super::ansi::strip;
use super::compact::{clip_chars, plural, thousands};
use super::vitest::{self, Budget};
use std::collections::HashMap;

/// Words that make a line worth showing after the failure lines (case-insensitive).
const ERROR_WORDS: [&str; 7] = [
    "error",
    "fail",
    "panic",
    "fatal",
    "exception",
    "traceback",
    "denied",
];

/// What a failure line holds, as test runners and compilers print it.
const FAILURE_MARKS: [&str; 9] = [
    " FAILED",
    "--- FAIL",
    "AssertionError",
    "error[E",
    "error TS",
    " error:",
    " ERROR:",
    "panicked",
    "Traceback (most recent call last)",
];

/// Most characters shown of one line.
const LINE_CHARS: usize = 400;

fn is_failure(t: &str) -> bool {
    let fail = t
        .strip_prefix("FAIL")
        .is_some_and(|rest| !rest.starts_with(|c: char| c.is_lowercase()));
    fail || t.starts_with("error:")
        || t.starts_with("ERROR:")
        || FAILURE_MARKS.iter().any(|mark| t.contains(mark))
}

fn holds_word(t: &str) -> bool {
    let bytes = t.as_bytes();
    ERROR_WORDS.iter().any(|word| {
        bytes
            .windows(word.len())
            .any(|at| at.eq_ignore_ascii_case(word.as_bytes()))
    })
}

/// Lines of one sort: the distinct ones, each with its first number and how often it comes.
#[derive(Default)]
struct Pick<'a> {
    entries: Vec<(usize, usize, &'a str)>,
    index: HashMap<&'a str, usize>,
    lines: usize,
}

impl<'a> Pick<'a> {
    /// Counts line `n`; past `most` distinct lines a new one is only counted.
    fn add(&mut self, n: usize, t: &'a str, most: usize) {
        self.lines += 1;
        if let Some(&at) = self.index.get(t) {
            self.entries[at].1 += 1;
        } else if self.entries.len() < most {
            self.index.insert(t, self.entries.len());
            self.entries.push((n, 1, t));
        }
    }

    /// Adds its entries to `out` while `room` (lines, characters) lasts, the first line of a
    /// result always; returns how many of its lines are left out.
    fn show(&self, out: &mut Vec<String>, room: &mut (usize, usize), line_chars: usize) -> usize {
        let mut shown = 0;
        for (n, count, t) in &self.entries {
            let times = if *count > 1 {
                format!(" (×{count})")
            } else {
                String::new()
            };
            let line = format!("{n}{times}: {}", clip_chars(t, line_chars));
            let size = line.chars().count() + 1;
            if room.0 == 0 || (size > room.1 && out.len() > 1) {
                break;
            }
            *room = (room.0 - 1, room.1.saturating_sub(size));
            shown += count;
            out.push(line);
        }
        self.lines - shown
    }
}

/// What failed in `text`: a failing Vitest log's digest, else its failure lines and then the
/// lines that only hold an error word, identical lines joined, numbered as in the whole text;
/// at most `max_lines` of them and about `max_chars` characters, a longer line cut; with how
/// many were left out and the line total. `reader` names what reads the text by line.
pub fn trim_log(text: &str, max_lines: usize, max_chars: usize, reader: &str) -> String {
    let plain = strip(text);
    let count = |n: usize, noun: &str| format!("{} {noun}{}", thousands(n), plural(n));
    let total = count(plain.lines().count(), "line");
    let most = max_lines.max(1);
    let budget = Budget {
        chars: max_chars,
        lines: most,
    };
    if let Some(digest) = vitest::failures(&plain, reader, budget) {
        return format!("Vitest's failures, of {total}\n{digest}");
    }
    let (mut failures, mut others) = (Pick::default(), Pick::default());
    for (i, line) in plain.lines().enumerate() {
        let t = line.trim();
        if is_failure(t) {
            failures.add(i + 1, t, most);
        } else if holds_word(t) {
            others.add(i + 1, t, most);
        }
    }
    if failures.lines + others.lines == 0 {
        return format!("No error lines found in {total}.");
    }
    let mut out = vec![String::new()];
    let mut room = (most, max_chars);
    let line_chars = LINE_CHARS.min(max_chars);
    let mut left_out = failures.show(&mut out, &mut room, line_chars);
    let titled = failures.lines > 0 && others.lines > 0;
    if titled {
        out.push("Lines that only hold an error word:".into());
    }
    let before = out.len();
    left_out += others.show(&mut out, &mut room, line_chars);
    if titled && out.len() == before {
        out.pop();
    }
    let mut counts = Vec::new();
    if failures.lines > 0 {
        counts.push(count(failures.lines, "failure line"));
    }
    if others.lines > 0 {
        let holds = if others.lines == 1 { "holds" } else { "hold" };
        let lines = count(others.lines, "line");
        counts.push(format!("{lines} that only {holds} an error word"));
    }
    out[0] = format!("{} of {total}", counts.join(" and "));
    if left_out > 0 {
        out[0].push_str(&format!("; {} left out", thousands(left_out)));
    }
    out.join("\n")
}
