//! One error block of Vitest's failure sections, read line by line ([`super::vitest`]): the
//! `FAIL` lines of the tests that share it, its message, the expected and received values or
//! the diff, and its first stack frame. Its key says which blocks are one error: the kind, the
//! whole message and diff, and the place, with only what changes from run to run left out
//! ([`normalise`]), so errors that differ in substance are never joined.

use super::compact::clip_chars;
use super::vitest::{Group, Kind};
use std::hash::{DefaultHasher, Hash, Hasher};

#[derive(PartialEq)]
enum Phase {
    Headers,
    Message,
    Body,
    Frames,
}

/// One error block being read.
pub(super) struct Block {
    group: Group,
    phase: Phase,
    timings: bool,
    in_diff: bool,
    key: DefaultHasher,
}

impl Block {
    /// A block of `kind` that starts at `line`, `example` being its first test (or its title).
    pub fn new(kind: Kind, line: usize, example: &str) -> Self {
        let mut key = DefaultHasher::new();
        kind.hash(&mut key);
        let mut group = Group {
            kind,
            count: 1,
            message: String::new(),
            more_lines: 0,
            detail: Vec::new(),
            more_detail: 0,
            example: clip_chars(example, 200),
            files: Vec::new(),
            place: None,
            line,
            varies: false,
        };
        if kind != Kind::Unhandled {
            group.add_file(example);
        }
        Self {
            group,
            phase: if kind == Kind::Unhandled {
                Phase::Message
            } else {
                Phase::Headers
            },
            timings: false,
            in_diff: false,
            key,
        }
    }

    /// The error it holds and its key, once its last line was read.
    pub fn end(mut self) -> (Group, u64) {
        self.group.place.hash(&mut self.key);
        (self.group, self.key.finish())
    }

    /// Reads its next line.
    pub fn line(&mut self, raw: &str) {
        let t = raw.trim();
        let g = &mut self.group;
        if self.phase == Phase::Headers {
            if let Some(name) = fail_name(raw) {
                g.count += 1;
                g.add_file(name);
                return;
            }
            self.phase = Phase::Message;
        }
        if let Some(frame) = t.strip_prefix("❯ ") {
            if g.place.is_none() {
                g.place = frame.split_whitespace().last().map(|p| clip_chars(p, 160));
            }
            self.phase = Phase::Frames;
            return;
        }
        match self.phase {
            Phase::Message if t.is_empty() && !g.message.is_empty() => self.phase = Phase::Body,
            Phase::Message if !t.is_empty() => {
                if g.message.is_empty() {
                    self.timings = !(t.contains("Assertion") || t.contains("expected"));
                    g.message = clip_chars(t, 300);
                } else {
                    g.more_lines += 1;
                }
                normalise(t, self.timings).hash(&mut self.key);
            }
            Phase::Body if t == "- Expected" || t == "+ Received" => self.in_diff = true,
            Phase::Body if !t.is_empty() => {
                t.hash(&mut self.key);
                let pair = t.starts_with("Expected: ") || t.starts_with("Received: ");
                if pair || (self.in_diff && t.starts_with(['-', '+'])) {
                    if g.detail.len() < 4 {
                        g.detail.push(clip_chars(t, 160));
                    } else {
                        g.more_detail += 1;
                    }
                }
            }
            Phase::Frames if g.kind == Kind::Unhandled => {
                let origin = t.strip_prefix("This error originated in \"");
                if let Some((file, _)) = origin.and_then(|o| o.split_once('"')) {
                    g.example = clip_chars(&format!("{}, from {file}", g.example), 200);
                }
            }
            _ => {}
        }
    }
}

/// The test a ` FAIL  file > test` line names.
pub(super) fn fail_name(raw: &str) -> Option<&str> {
    raw.trim_start().strip_prefix("FAIL ").map(str::trim)
}

impl Group {
    /// Notes the test file of `name` (a `FAIL` line's test, or a file already found): what
    /// stands before the first ` > `, without the project (`main  file`, `|main| file`) and a
    /// suite's ` [ file ]`.
    pub(super) fn add_file(&mut self, name: &str) {
        let head = name.split(" > ").next().unwrap_or(name);
        let head = head.split(" [ ").next().unwrap_or(head);
        let head = head.rsplit("  ").next().unwrap_or(head);
        let project = head.strip_prefix('|').and_then(|h| h.split_once("| "));
        let file = clip_chars(project.map_or(head, |(_, file)| file).trim(), 200);
        if !self.files.contains(&file) {
            self.files.push(file);
        }
    }
}

/// `line` with what changes from run to run replaced by `#`, so that two blocks of one error
/// share a key: a memory address (`0x7ffe2abc`), a port of the local machine, and with
/// `timings` (never for an assertion, whose numbers are its substance) a count of milliseconds.
pub(super) fn normalise(line: &str, timings: bool) -> String {
    let b = line.as_bytes();
    let run = |from: usize, test: fn(&u8) -> bool| b[from..].iter().take_while(|c| test(c)).count();
    let mut out = String::with_capacity(line.len());
    let (mut i, mut copied) = (0, 0);
    while i < b.len() {
        let after_word = i > 0 && (b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'.');
        if !b[i].is_ascii_digit() || after_word {
            i += 1;
            continue;
        }
        let digits = run(i, u8::is_ascii_digit);
        let hex = if digits == 1 && b[i] == b'0' && b.get(i + 1) == Some(&b'x') {
            run(i + 2, u8::is_ascii_hexdigit)
        } else {
            0
        };
        let local = ["localhost:", "127.0.0.1:", "[::1]:"]
            .iter()
            .any(|host| line[..i].ends_with(host));
        let mut end = i + digits;
        if timings && b.get(end) == Some(&b'.') {
            end += 1 + run(end + 1, u8::is_ascii_digit);
        }
        let ms = timings
            && line[end..].starts_with("ms")
            && !b.get(end + 2).is_some_and(u8::is_ascii_alphanumeric);
        if hex >= 4 {
            out.push_str(&line[copied..i + 2]);
            copied = i + 2 + hex;
        } else if local || ms {
            out.push_str(&line[copied..i]);
            copied = if ms { end } else { i + digits };
        } else {
            i += digits;
            continue;
        }
        out.push('#');
        i = copied;
    }
    out.push_str(&line[copied..]);
    out
}
