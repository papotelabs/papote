//! How `terminal.read` and `terminal.write`'s wait shape the line log for an agent (wiki:
//! Terminal plugin, "What a read returns, and what it costs"; Token savings): the log is
//! already stripped of escape sequences, `\r`-folded and right-trimmed by `papote-terminal`;
//! here it is **capped**, then **compacted**.
//!
//! - **Capped** at `agentReadChars` and `agentReadLines`. A read from a cursor keeps the
//!   **head** and says `more`, with the cursor to continue from; a read of the last lines keeps
//!   the **tail**. Both count the lines left out. A line longer than the whole cap is cut.
//! - **Compacted:** a run of blank lines becomes one; a run of identical lines becomes the
//!   first and `… repeated N times`. Positions (`from`, `cursor`) are the log's, counted
//!   before compaction, so they stay valid cursors.

use papote_terminal::session::LogRead;

/// The caps of one read: `agentReadChars` and `agentReadLines` (or the asked lower values).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Caps {
    pub chars: usize,
    pub lines: usize,
}

/// Which end of an over-long read is kept.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    /// The first lines: a read from a cursor, continued with `more`.
    Head,
    /// The last lines: what happened last matters.
    Tail,
}

/// A read, capped and compacted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shaped {
    /// The text given to the agent.
    pub text: String,
    /// The log position of the text's first character.
    pub from: u64,
    /// Where the next read continues.
    pub cursor: u64,
    /// A head read left later output out: read again from `cursor`.
    pub more: bool,
    /// Lines left out by the caps (earlier ones for a tail read, later ones for a head read).
    pub omitted: usize,
    /// Characters the log had already lost before `from` (its own limits).
    pub dropped: u64,
    /// Where the read began before the caps: `read { cursor: start }` gives what a tail read
    /// left out.
    pub start: u64,
}

/// `read` cut to `caps` at the end `keep` says, then compacted.
pub(crate) fn shape(read: LogRead, keep: Keep, caps: Caps) -> Shaped {
    let caps = Caps {
        chars: caps.chars.max(1),
        lines: caps.lines.max(1),
    };
    let finished_chars = usize::try_from(read.cursor.saturating_sub(read.from)).unwrap_or(0);
    let split = byte_at(&read.text, finished_chars);
    let (finished, writing) = read.text.split_at(split);
    let mut lines: Vec<&str> = finished.split_inclusive('\n').collect();
    if !writing.is_empty() {
        lines.push(writing);
    }
    let mut shaped = match keep {
        Keep::Head => head(&lines, read.from, read.cursor, caps),
        Keep::Tail => tail(&lines, read.from, read.cursor, caps),
    };
    shaped.text = compact(&shaped.text);
    shaped.dropped = read.dropped_chars;
    shaped.start = read.from;
    shaped
}

fn chars(s: &str) -> usize {
    s.chars().count()
}

/// The byte offset of character `n` of `s` (its length when shorter).
fn byte_at(s: &str, n: usize) -> usize {
    s.char_indices().nth(n).map_or(s.len(), |(i, _)| i)
}

fn head(lines: &[&str], from: u64, end: u64, caps: Caps) -> Shaped {
    let mut text = String::new();
    let (mut used, mut kept) = (0, 0);
    for line in lines {
        let n = chars(line);
        if kept == caps.lines || used + n > caps.chars {
            break;
        }
        text.push_str(line);
        used += n;
        kept += 1;
    }
    if kept == 0
        && let Some(first) = lines.first()
    {
        // One line longer than the whole cap: its start, and the rest from the cursor (never
        // past the finished lines: the line being written is read again whole).
        text.push_str(&first[..byte_at(first, caps.chars)]);
        let cursor = (from + caps.chars as u64).min(end);
        return Shaped {
            text,
            from,
            cursor,
            more: cursor < end,
            omitted: lines.len() - 1,
            dropped: 0,
            start: 0,
        };
    }
    let omitted = lines.len() - kept;
    // The line being written is never counted in a cursor: a later read gives it again.
    let cursor = if omitted == 0 {
        end
    } else {
        (from + used as u64).min(end)
    };
    Shaped {
        text,
        from,
        cursor,
        more: omitted > 0,
        omitted,
        dropped: 0,
        start: 0,
    }
}

fn tail(lines: &[&str], from: u64, end: u64, caps: Caps) -> Shaped {
    let writing = lines
        .last()
        .filter(|l| !l.ends_with('\n'))
        .map(|l| chars(l));
    let (mut used, mut kept) = (0, 0);
    for line in lines.iter().rev() {
        let n = chars(line);
        if kept == caps.lines || used + n > caps.chars {
            break;
        }
        used += n;
        kept += 1;
    }
    let first = lines.len() - kept;
    let mut text: String = lines[first..].concat();
    let mut finished_kept = used - writing.filter(|_| kept > 0).unwrap_or(0);
    if kept == 0
        && let Some(last) = lines.last()
    {
        // One line longer than the whole cap: its end.
        let n = chars(last);
        text = last[byte_at(last, n - caps.chars)..].to_owned();
        if writing.is_none() {
            finished_kept = caps.chars;
        }
    }
    Shaped {
        text,
        from: end.saturating_sub(finished_kept as u64).max(from),
        cursor: end,
        more: false,
        // With no whole line kept, the last one is there in part.
        omitted: if kept == 0 {
            lines.len().saturating_sub(1)
        } else {
            first
        },
        dropped: 0,
        start: 0,
    }
}

/// Blank runs to one blank line, identical runs to the first and `… repeated N times`.
fn compact(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut lines = text.split_inclusive('\n').peekable();
    while let Some(line) = lines.next() {
        let blank = line == "\n";
        let mut count = 1;
        // The line being written (no `\n`) is never folded into a run: it may still grow.
        while line.ends_with('\n') && lines.next_if(|next| *next == line).is_some() {
            count += 1;
        }
        out.push_str(line);
        if count > 1 && !blank {
            out.push_str(&format!("… repeated {count} times\n"));
        }
    }
    out
}

#[cfg(test)]
#[path = "terminal_shape_tests.rs"]
mod tests;
