//! The line log: a session's output with the escape sequences removed, for agents' reads
//! (wiki: Terminal plugin, "What a read returns, and what it costs").
//!
//! It strips as the bytes arrive, with a VT parser that keeps its state between chunks, so a
//! chunk cut inside a sequence or a UTF-8 character loses nothing. It is a line printer, not a
//! screen: `\r` takes the column back so a progress bar overwrites itself and stays one line;
//! a cursor move along the line (`CSI C`, `D`, `G`), the erasures of a line (`CSI K`, `X`),
//! backspace and tab are followed, because the Windows console writes runs of spaces and
//! redraws of a line that way. A jump to an absolute position (`CSI H`) ends the line, and
//! the output of a full-screen program (the alternate screen) is left out: it is a screen,
//! which `read { screen: true }` gives from the emulator.
//!
//! A position in the log, the agents' `cursor`, counts characters of finished lines, each
//! with its `\n`, since the session began.

use alacritty_terminal::vte::{Params, Parser, Perform};
use std::collections::VecDeque;

/// The longest line kept: a longer one is cut into lines of this length, so a flood with no
/// newline cannot grow one line without bound.
const MAX_LINE_CHARS: usize = 4096;

/// The most text the log keeps, whatever its line count: 50,000 lines of 4,096 characters
/// would be gigabytes.
const MAX_LOG_BYTES: usize = 16 * 1024 * 1024;

/// What a read of the log gives.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogRead {
    /// The finished lines read, each ending with `\n`, then the line being written (a prompt
    /// waiting for input), if any, without one. Trailing spaces are removed.
    pub text: String,
    /// The position of the text's first finished character.
    pub from: u64,
    /// The position after the last finished line: read from here next time. The line being
    /// written is not counted: a later read gives it again, finished or grown.
    pub cursor: u64,
    /// Characters between the asked position and the oldest one the log still holds, lost to
    /// its limits; 0 when nothing was lost.
    pub dropped_chars: u64,
}

/// The stripped lines of one session, the newest `max_lines` of them.
pub(crate) struct LineLog {
    parser: Parser,
    lines: Lines,
}

impl LineLog {
    pub(crate) fn new(max_lines: usize) -> Self {
        Self {
            parser: Parser::new(),
            lines: Lines {
                kept: VecDeque::new(),
                bytes: 0,
                max_lines: max_lines.max(1),
                end: 0,
                line: Vec::new(),
                col: 0,
                alternate: false,
            },
        }
    }

    /// Strips and appends output; bytes may be cut anywhere.
    pub(crate) fn push(&mut self, chunk: &[u8]) {
        self.parser.advance(&mut self.lines, chunk);
    }

    /// The position after the last finished line.
    pub(crate) fn end(&self) -> u64 {
        self.lines.end
    }

    /// The line being written (a prompt waiting for input), trailing spaces removed: what
    /// [`LineLog::since`] gives after the finished lines.
    pub(crate) fn pending(&self) -> String {
        self.lines.pending()
    }

    /// What came after position `cursor`. A cursor older than the log starts at its oldest
    /// line and says how much was dropped; one past the end reads nothing but the line being
    /// written.
    pub(crate) fn since(&self, cursor: u64) -> LogRead {
        let lines = &self.lines;
        let start = lines.start();
        let from = cursor.clamp(start, lines.end);
        let mut text = String::new();
        let first = lines
            .kept
            .partition_point(|(at, line)| at + len(line) <= from);
        for (at, line) in lines.kept.range(first..) {
            let skip = usize::try_from(from.saturating_sub(*at)).unwrap_or(usize::MAX);
            text.extend(line.chars().skip(skip));
            text.push('\n');
        }
        text.push_str(&lines.pending());
        LogRead {
            text,
            from,
            cursor: lines.end,
            dropped_chars: start.saturating_sub(cursor),
        }
    }

    /// The last `count` lines, the line being written being the last when there is one.
    pub(crate) fn tail(&self, count: usize) -> LogRead {
        let lines = &self.lines;
        let writing = !lines.pending().is_empty();
        let finished = count.saturating_sub(usize::from(writing));
        let first = lines.kept.len().saturating_sub(finished);
        let from = lines.kept.get(first).map_or(lines.end, |(at, _)| *at);
        self.since(from)
    }
}

/// The parser's side of the log: finished lines and the line being written.
struct Lines {
    /// Finished lines, each with its position.
    kept: VecDeque<(u64, String)>,
    /// The bytes of the text in `kept`.
    bytes: usize,
    max_lines: usize,
    /// The position after the last finished line.
    end: u64,
    /// The line being written, by column.
    line: Vec<char>,
    col: usize,
    /// Whether a full-screen program has the alternate screen on.
    alternate: bool,
}

/// A finished line's length in positions: its characters and its `\n`.
fn len(line: &str) -> u64 {
    line.chars().count() as u64 + 1
}

impl Lines {
    fn start(&self) -> u64 {
        self.kept.front().map_or(self.end, |(at, _)| *at)
    }

    fn pending(&self) -> String {
        let text: String = self.line.iter().collect();
        text.trim_end().to_owned()
    }

    /// Ends the line being written, dropping the oldest lines past the limits.
    fn finish_line(&mut self) {
        let text = self.pending();
        self.line.clear();
        self.col = 0;
        let at = self.end;
        self.end += len(&text);
        self.bytes += text.len();
        self.kept.push_back((at, text));
        while self.kept.len() > self.max_lines || self.bytes > MAX_LOG_BYTES {
            let Some((_, gone)) = self.kept.pop_front() else {
                break;
            };
            self.bytes -= gone.len();
        }
    }

    fn move_to(&mut self, col: usize) {
        self.col = col.min(MAX_LINE_CHARS);
    }
}

/// The first parameter of a sequence, `default` when absent or 0.
fn first(params: &Params, default: usize) -> usize {
    nth(params, 0, default)
}

fn nth(params: &Params, index: usize, default: usize) -> usize {
    match params.iter().nth(index).and_then(|p| p.first()) {
        Some(0) | None => default,
        Some(n) => usize::from(*n),
    }
}

impl Perform for Lines {
    fn print(&mut self, c: char) {
        if self.alternate {
            return;
        }
        if self.col >= MAX_LINE_CHARS {
            self.finish_line();
        }
        if self.col < self.line.len() {
            self.line[self.col] = c;
        } else {
            self.line.resize(self.col, ' ');
            self.line.push(c);
        }
        self.col += 1;
    }

    fn execute(&mut self, byte: u8) {
        if self.alternate {
            return;
        }
        match byte {
            b'\n' => self.finish_line(),
            b'\r' => self.col = 0,
            b'\t' => self.move_to((self.col / 8 + 1) * 8),
            0x08 => self.col = self.col.saturating_sub(1),
            _ => {}
        }
    }

    fn csi_dispatch(&mut self, params: &Params, intermediates: &[u8], _ignore: bool, c: char) {
        if intermediates == b"?" && matches!(c, 'h' | 'l') {
            let alternate = params
                .iter()
                .any(|p| matches!(p.first(), Some(47 | 1047 | 1049)));
            if alternate {
                self.alternate = c == 'h';
            }
            return;
        }
        if self.alternate || !intermediates.is_empty() {
            return;
        }
        match c {
            'C' => self.move_to(self.col + first(params, 1)),
            'D' => self.col = self.col.saturating_sub(first(params, 1)),
            'G' | '`' => self.move_to(first(params, 1) - 1),
            'H' | 'f' => {
                if !self.pending().is_empty() {
                    self.finish_line();
                }
                self.move_to(nth(params, 1, 1) - 1);
            }
            'K' => match params.iter().next().and_then(|p| p.first()).copied() {
                None | Some(0) => self.line.truncate(self.col),
                Some(1) => {
                    let upto = (self.col + 1).min(self.line.len());
                    self.line[..upto].fill(' ');
                }
                Some(_) => self.line.clear(),
            },
            'X' => {
                let upto = (self.col + first(params, 1)).min(self.line.len());
                if self.col < upto {
                    self.line[self.col..upto].fill(' ');
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "log_tests.rs"]
mod tests;
