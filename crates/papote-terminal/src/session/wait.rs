//! Waiting on a session after a write, so an agent does not poll (wiki: Terminal plugin, MCP
//! tools, `write`'s `wait`): until the output has been quiet for a while, until a pattern
//! matches the output since the write, until the program exits, or until a timeout.
//!
//! With a pattern, only a match, the exit or the timeout end the wait: `quietMs` applies
//! only without one, so a pattern arriving after a long silence is still caught.
//!
//! The pattern is matched against the **line log** (escape sequences stripped, `\r` folded,
//! [`super::log`]) from the write on, past the echo of what was typed (when the write is
//! text, and the echo shows in the first lines; without echo everything counts). It is a
//! regular expression of the `regex` crate, whose engine runs in linear time and has no
//! look-around or back-references; its length and its compiled size are bounded, and each
//! check reads at most the last [`HAYSTACK_CHARS`] of the output since the write.

use super::access::Caller;
use super::run::Shared;
use super::{Session, SessionError, SessionEvent, SessionState};
use regex::{Regex, RegexBuilder};
use serde::Serialize;
use std::iter::Peekable;
use std::ops::RangeInclusive;
use std::str::Chars;
use std::time::Duration;
use tokio::sync::broadcast::{self, error::RecvError, error::TryRecvError};
use tokio::time::{Instant, sleep_until};

/// The range of `quietMs`, in milliseconds.
pub const QUIET_MS: RangeInclusive<u64> = 50..=10_000;
/// `quietMs` when not given.
pub const QUIET_MS_DEFAULT: u64 = 500;
/// The range of `timeoutS`, in seconds, before the setting `agentWaitMaxS` lowers its top.
pub const TIMEOUT_S: RangeInclusive<u64> = 1..=110;
/// `timeoutS` when not given (lowered to `agentWaitMaxS` when that is less).
pub const TIMEOUT_S_DEFAULT: u64 = 10;
/// The range of the setting `agentWaitMaxS`: a tool call has 120 s.
pub const WAIT_MAX_S: RangeInclusive<u64> = 5..=110;
/// The longest `until` pattern, in characters.
pub const MAX_PATTERN_CHARS: usize = 1_000;
/// The most memory a compiled pattern may take (the `regex` crate's size limits), which also
/// bounds the time to compile it.
const PATTERN_BYTES: usize = 1 << 20;
/// The most finished output since the write that one check reads, in characters: its end,
/// where what the agent waits for appears.
pub const HAYSTACK_CHARS: u64 = 64 * 1024;

/// What to wait for after a write, checked and ready.
#[derive(Debug, Clone)]
pub struct Wait {
    quiet: Duration,
    until: Option<Regex>,
    timeout: Duration,
}

/// Why a wait's arguments are refused. The messages are for the agent.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WaitError {
    /// `quietMs` out of its range.
    #[error("quietMs must be {} to {}", QUIET_MS.start(), QUIET_MS.end())]
    Quiet,
    /// `timeoutS` out of its range.
    #[error("timeoutS must be 1 to {max} (the setting agentWaitMaxS)")]
    Timeout {
        /// The highest allowed now.
        max: u64,
    },
    /// `until` longer than [`MAX_PATTERN_CHARS`].
    #[error("until is longer than {MAX_PATTERN_CHARS} characters")]
    PatternTooLong,
    /// `until` is not a pattern the engine takes (look-around, back-references, a syntax
    /// error) or compiles too large.
    #[error("until is not a usable regular expression: {0}")]
    Pattern(String),
}

/// What ended a wait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WaitEnd {
    /// `until` matched the output since the write.
    Matched,
    /// No output came for `quietMs`.
    Quiet,
    /// `timeoutS` passed first.
    Timeout,
    /// The program exited.
    Exit,
}

/// The end of a wait, and where its output is in the line log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waited {
    /// What ended it.
    pub reason: WaitEnd,
    /// The log's position when the wait began (before the write): `read_since(from)` gives
    /// the output since.
    pub from: u64,
    /// The log's position when it ended.
    pub cursor: u64,
}

impl Wait {
    /// Checks `quietMs`, `until` and `timeoutS` (each `None` for its default) against their
    /// ranges, `timeoutS` against the setting `agentWaitMaxS` (`wait_max_s`, clamped to
    /// [`WAIT_MAX_S`]), and compiles `until`.
    pub fn new(
        quiet_ms: Option<u64>,
        until: Option<&str>,
        timeout_s: Option<u64>,
        wait_max_s: u64,
    ) -> Result<Self, WaitError> {
        let max = wait_max_s.clamp(*WAIT_MAX_S.start(), *WAIT_MAX_S.end());
        let quiet_ms = quiet_ms.unwrap_or(QUIET_MS_DEFAULT);
        if !QUIET_MS.contains(&quiet_ms) {
            return Err(WaitError::Quiet);
        }
        let timeout_s = timeout_s.unwrap_or(TIMEOUT_S_DEFAULT.min(max));
        if !(*TIMEOUT_S.start()..=max).contains(&timeout_s) {
            return Err(WaitError::Timeout { max });
        }
        let until = until.map(compile).transpose()?;
        Ok(Self {
            quiet: Duration::from_millis(quiet_ms),
            until,
            timeout: Duration::from_secs(timeout_s),
        })
    }
}

fn compile(pattern: &str) -> Result<Regex, WaitError> {
    if pattern.chars().count() > MAX_PATTERN_CHARS {
        return Err(WaitError::PatternTooLong);
    }
    RegexBuilder::new(pattern)
        .size_limit(PATTERN_BYTES)
        .dfa_size_limit(PATTERN_BYTES)
        .build()
        .map_err(|e| WaitError::Pattern(e.to_string()))
}

impl Session {
    /// The line log's position now: the `cursor` a read from here would start at.
    pub fn log_cursor(&self) -> u64 {
        self.shared().lock().log.end()
    }

    /// Types `bytes` for `caller` (the rules of [`Session::write_as`]), then waits as `wait`
    /// says. Nothing that comes after the write is missed: the wait listens before it.
    /// Cancel-safe: dropping the future (the engine's Stop) stops the wait, not the session.
    pub async fn write_and_wait(
        &self,
        caller: &Caller,
        bytes: &[u8],
        wait: &Wait,
    ) -> Result<Waited, SessionError> {
        let events = self.subscribe();
        let mark = Mark::now(self.shared());
        self.write_as(caller, bytes).await?;
        let echo = typed_line(bytes);
        Ok(wait_on(self.shared(), events, &mark, wait, echo.as_deref()).await)
    }

    /// Waits as `wait` says for the output after log position `from`, as
    /// [`Session::write_and_wait`] does after its write.
    pub async fn wait(&self, from: u64, wait: &Wait) -> Waited {
        let mark = Mark {
            from,
            pending: String::new(),
        };
        wait_on(self.shared(), self.subscribe(), &mark, wait, None).await
    }
}

/// Where the output a wait matches begins: the log's position before the write, and the
/// line that was being written then (the shell's prompt, typically). [`LineLog::since`]
/// gives that line again after `from`, so without skipping it a pattern for the prompt would
/// match the one on screen before the write and end the wait before the command ran.
///
/// [`LineLog::since`]: super::log::LineLog::since
pub(crate) struct Mark {
    from: u64,
    pending: String,
}

impl Mark {
    /// The log's position and its line being written, read under one lock.
    pub(crate) fn now(shared: &Shared) -> Self {
        let state = shared.lock();
        Self {
            from: state.log.end(),
            pending: state.log.pending(),
        }
    }
}

/// The wait itself, on the session's state and a receiver taken before `mark` was read.
pub(crate) async fn wait_on(
    shared: &Shared,
    mut events: broadcast::Receiver<SessionEvent>,
    mark: &Mark,
    wait: &Wait,
    echo: Option<&str>,
) -> Waited {
    let from = mark.from;
    let started = Instant::now();
    let deadline = started + wait.timeout;
    let mut quiet_at = started + wait.quiet;
    // With a pattern the quiet timer is off: only a match, the exit or the timeout end it.
    let quiet_applies = wait.until.is_none();
    let mut ended = shared.lock().status != SessionState::Running;
    let reason = loop {
        if matches(shared, mark, wait, echo) {
            break WaitEnd::Matched;
        }
        if ended {
            break WaitEnd::Exit;
        }
        tokio::select! {
            event = events.recv() => {
                let mut output = false;
                let mut next = Some(event.map_err(Lost::from));
                while let Some(event) = next.take() {
                    match event {
                        Ok(SessionEvent::Output { .. }) | Err(Lost::Lagged) => output = true,
                        Ok(SessionEvent::Ended { .. }) | Err(Lost::Closed) => ended = true,
                        Ok(_) => {}
                    }
                    // What else is queued is taken at once: one check for a burst.
                    next = match events.try_recv() {
                        Ok(event) => Some(Ok(event)),
                        Err(TryRecvError::Lagged(_)) => Some(Err(Lost::Lagged)),
                        Err(TryRecvError::Closed) => Some(Err(Lost::Closed)),
                        Err(TryRecvError::Empty) => None,
                    };
                }
                if output {
                    quiet_at = Instant::now() + wait.quiet;
                }
            }
            () = sleep_until(quiet_at), if quiet_applies => break WaitEnd::Quiet,
            () = sleep_until(deadline) => break WaitEnd::Timeout,
        }
    };
    Waited {
        reason,
        from,
        cursor: shared.lock().log.end(),
    }
}

/// A receiver's loss: it fell behind (output came), or the session's sender is gone.
enum Lost {
    Lagged,
    Closed,
}

impl From<RecvError> for Lost {
    fn from(error: RecvError) -> Self {
        match error {
            RecvError::Lagged(_) => Lost::Lagged,
            RecvError::Closed => Lost::Closed,
        }
    }
}

/// How many leading lines of the new output may hold the echo (a redrawn prompt can add a
/// blank line or two before it).
const ECHO_LINES: usize = 3;

/// The last line of what was typed, without escape sequences, control keys and the trailing
/// newline: what the terminal echoes back. `None` when nothing printable was typed.
fn typed_line(bytes: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut plain = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\x1b' => skip_escape(&mut chars),
            '\r' | '\n' => plain.push('\n'),
            c if c.is_control() => {}
            c => plain.push(c),
        }
    }
    let line = plain.lines().rev().map(str::trim).find(|l| !l.is_empty())?;
    Some(line.to_owned())
}

/// Skips what follows an `ESC`: a CSI sequence (parameters up to a final byte `@`..`~`), or
/// otherwise one character.
fn skip_escape(chars: &mut Peekable<Chars<'_>>) {
    if chars.next_if_eq(&'[').is_some() {
        chars.find(|next| ('@'..='~').contains(next));
    } else {
        chars.next();
    }
}

/// Where the output after the echo of `echo` begins in `text` (the output since the write):
/// past the first of its leading lines that ends with the typed line, whatever prompt the
/// shell redrew before it. 0 when the echo never appears (echo off, a password prompt); the
/// whole text when it is still arriving.
fn after_echo(text: &str, echo: &str) -> usize {
    let mut offset = 0;
    for line in text.split_inclusive('\n').take(ECHO_LINES) {
        let end = offset + line.len();
        let body = line.trim_end();
        if body.ends_with(echo) {
            return end;
        }
        if !line.ends_with('\n') && echo_in_progress(body, echo) {
            return end;
        }
        offset = end;
    }
    0
}

/// Whether the unfinished line `body` ends with the start of `echo`: it is being typed.
/// Only the suffixes no longer than `echo` can be its start, so only the last
/// `echo.chars().count()` characters of `body` are tried: a check on every output burst
/// stays linear in the echo's length, not quadratic in the line's.
fn echo_in_progress(body: &str, echo: &str) -> bool {
    let longest = echo.chars().count();
    let tail = body
        .char_indices()
        .rev()
        .take(longest)
        .last()
        .map_or(body.len(), |(i, _)| i);
    body[tail..]
        .char_indices()
        .any(|(i, _)| echo.starts_with(&body[tail + i..]))
}

/// Whether `until` matches the end of the output since `mark`, past the line that was being
/// written at the mark and the echo of what was typed (`echo`, see [`typed_line`]) when
/// there is one.
fn matches(shared: &Shared, mark: &Mark, wait: &Wait, echo: Option<&str>) -> bool {
    let Some(until) = &wait.until else {
        return false;
    };
    let text = {
        let state = shared.lock();
        let start = mark
            .from
            .max(state.log.end().saturating_sub(HAYSTACK_CHARS));
        let mut text = state.log.since(start).text;
        // The prompt and the echo are at the start of the output: out of a flooded haystack
        // there are none. A line redrawn since the mark (it no longer starts with what it
        // held) has lost the old prompt, so nothing is skipped for it.
        if start == mark.from {
            if text.starts_with(&mark.pending) {
                text.drain(..mark.pending.len());
            }
            if let Some(echo) = echo {
                text.drain(..after_echo(&text, echo));
            }
        }
        text
    };
    until.is_match(&text)
}

#[cfg(test)]
#[path = "wait_tests.rs"]
mod tests;
