//! A plugin's stderr, kept with a cap: the last [`TAIL_BYTES`] for failure messages, and the
//! first [`ECHO_LINES`] lines echoed to the server's own stderr for development.

use std::sync::Mutex;
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, BufReader};

/// Bytes of stderr kept.
pub const TAIL_BYTES: usize = 64 * 1024;
/// Lines echoed to the server's stderr per process; the rest are only kept.
pub const ECHO_LINES: usize = 200;
/// Longest echoed line, in characters.
const ECHO_WIDTH: usize = 500;
/// Longest line read, in bytes: the rest of a longer one is skipped. No more than the tail
/// keeps, so nothing a longer cap would read could be kept.
const LINE_BYTES: usize = TAIL_BYTES;

/// Skips the rest of a line, through its newline, without keeping it. `false` at the end of
/// the pipe or on an error.
async fn skip_line<R: AsyncBufRead + Unpin>(reader: &mut R) -> bool {
    loop {
        let (used, done) = match reader.fill_buf().await {
            Ok([]) | Err(_) => return false,
            Ok(chunk) => match chunk.iter().position(|b| *b == b'\n') {
                Some(at) => (at + 1, true),
                None => (chunk.len(), false),
            },
        };
        reader.consume(used);
        if done {
            return true;
        }
    }
}

/// `text` with its control characters escaped as Rust writes them (`\r`, `\u{1b}`), so a
/// plugin's stderr cannot move the cursor, recolour or rewrite lines of the server's console.
/// Tabs are kept.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() && c != '\t' {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// `text` as one line of the server's log may show a plugin's words: cut to [`ECHO_WIDTH`]
/// characters, its control characters escaped ([`escape`]). Formatting stops at the cut, so a
/// 4 MiB value is never written out whole first.
pub(crate) fn shown(text: std::fmt::Arguments<'_>) -> String {
    /// Keeps the first [`ECHO_WIDTH`] characters, then fails the formatting.
    struct Capped {
        kept: String,
        chars: usize,
        cut: bool,
    }
    impl std::fmt::Write for Capped {
        fn write_str(&mut self, s: &str) -> std::fmt::Result {
            for c in s.chars() {
                if self.chars == ECHO_WIDTH {
                    self.cut = true;
                    return Err(std::fmt::Error);
                }
                self.kept.push(c);
                self.chars += 1;
            }
            Ok(())
        }
    }
    let mut out = Capped {
        kept: String::new(),
        chars: 0,
        cut: false,
    };
    // An error is the cut (or a `Display` that failed): what was kept is shown either way.
    let _ = std::fmt::Write::write_fmt(&mut out, text);
    let mut line = escape(&out.kept);
    if out.cut {
        line.push_str(" [cut]");
    }
    line
}

/// The end of one process's stderr.
pub struct StderrTail {
    label: String,
    text: Mutex<String>,
}

impl StderrTail {
    /// An empty tail for the plugin `label`.
    pub fn new(label: String) -> Self {
        Self {
            label,
            text: Mutex::new(String::new()),
        }
    }

    fn push(&self, line: &str) {
        let mut text = self.text.lock().unwrap_or_else(|p| p.into_inner());
        text.push_str(line);
        text.push('\n');
        if text.len() > TAIL_BYTES {
            let mut cut = text.len() - TAIL_BYTES;
            while !text.is_char_boundary(cut) {
                cut += 1;
            }
            text.drain(..cut);
        }
    }

    /// Reads `pipe` to its end. A line is read through at most [`LINE_BYTES`]: a longer one is
    /// cut there and the rest of it skipped, so a plugin writing without a newline cannot grow
    /// the server's memory.
    pub async fn read_from(&self, pipe: impl AsyncRead + Unpin) {
        let mut lines = BufReader::new(pipe);
        let mut buf = Vec::new();
        let mut echoed = 0usize;
        loop {
            buf.clear();
            match (&mut lines)
                .take(LINE_BYTES as u64 + 1)
                .read_until(b'\n', &mut buf)
                .await
            {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            let cut = buf.last() != Some(&b'\n') && buf.len() > LINE_BYTES;
            if cut {
                buf.truncate(LINE_BYTES);
            }
            let line = String::from_utf8_lossy(&buf);
            let mut line = line.trim_end().to_owned();
            if cut {
                line.push_str(" [cut: longer than the line limit]");
            }
            self.push(&line);
            if echoed < ECHO_LINES {
                let shown: String = line.chars().take(ECHO_WIDTH).collect();
                eprintln!("papote-server: plugin {}: {}", self.label, escape(&shown));
            } else if echoed == ECHO_LINES {
                eprintln!(
                    "papote-server: plugin {}: further stderr is kept, not echoed",
                    self.label
                );
            }
            echoed = echoed.saturating_add(1);
            if cut && !skip_line(&mut lines).await {
                return;
            }
        }
    }

    /// The last `n` lines.
    pub fn last_lines(&self, n: usize) -> String {
        let text = self.text.lock().unwrap_or_else(|p| p.into_inner());
        let lines: Vec<&str> = text.lines().collect();
        lines[lines.len().saturating_sub(n)..].join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_the_end() {
        let tail = StderrTail::new("t".into());
        for i in 0..20_000 {
            tail.push(&format!("line {i}"));
        }
        assert!(tail.text.lock().unwrap_or_else(|p| p.into_inner()).len() <= TAIL_BYTES);
        assert_eq!(tail.last_lines(2), "line 19998\nline 19999");
    }

    /// A line far over the cap with no newline is cut, and the lines after it are read.
    #[tokio::test]
    async fn a_line_over_the_cap_is_cut_and_reading_goes_on() {
        let tail = StderrTail::new("t".into());
        let mut input = vec![b'x'; LINE_BYTES * 8];
        input.extend_from_slice(b"\nnext\n");
        tail.read_from(input.as_slice()).await;
        let text = tail.last_lines(2);
        let (long, next) = text.split_once('\n').unwrap_or_default();
        assert!(
            long.ends_with("[cut: longer than the line limit]"),
            "{long:.80}"
        );
        assert!(long.len() < LINE_BYTES + 64, "{}", long.len());
        assert_eq!(next, "next");
    }

    /// Endless output with no newline at all ends with the pipe, kept within the cap.
    #[tokio::test]
    async fn output_with_no_newline_ends_with_the_pipe() {
        let tail = StderrTail::new("t".into());
        let input = vec![b'y'; LINE_BYTES * 3 + 5];
        tail.read_from(input.as_slice()).await;
        assert!(tail.last_lines(1).ends_with("limit]"));
    }

    #[test]
    fn control_characters_are_escaped_when_echoed() {
        assert_eq!(
            escape("ok\r\u{1b}[2K\u{9b}31m\tdone é"),
            "ok\\r\\u{1b}[2K\\u{9b}31m\tdone é"
        );
    }
}
