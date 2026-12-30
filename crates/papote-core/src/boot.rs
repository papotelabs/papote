//! The sidecar's start-up lines: what `papote-server` prints on stdout while it starts, up to
//! and including its ready line, and how the app reads them.
//!
//! Every line is one JSON object with an `event` tag:
//!
//! ```text
//! {"event":"boot","api":1}                         first line: the API the lines follow
//! {"event":"step","step":"plugins"}                a step begins
//! {"event":"progress","done":14,"total":17}        how far the current step is
//! {"event":"log","text":"files 1.4.0 found (2 ms)"}  a line for the details log
//! {"event":"waiting","text":"calendar 1.2.0"}      what the current step waits on now
//! {"event":"failed","kind":"port-in-use","reason":"port 4317 is already used by another program."}
//! {"event":"ready","port":4317,"api":1}            last line: serving
//! ```
//!
//! The reader is strict, as the ready line always was: a line too long, not one of these
//! objects (an unknown field included), with a control or bidirectional-override character in
//! its text, or past [`MAX_LINES`] ends the start as a failure, never as a guess. The writer
//! side cleans its text with [`clean_text`] so that what it prints always reads back.
//! Pure: no IO, so both ends test it alone.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// The longest line read, in bytes, end of line included. Past it the start fails, so a
/// runaway child cannot make the app buffer without bound.
pub const MAX_LINE: u64 = 4096;

/// The most lines read before the ready line.
pub const MAX_LINES: usize = 4096;

/// The longest `text` or `reason`, in characters.
pub const MAX_TEXT: usize = 400;

/// The largest `total` a `progress` line may give.
pub const MAX_TOTAL: u32 = 100_000;

/// The start-up steps, in the order the server goes through them. Serialized `"server"`,
/// `"plugins"`, `"workspace"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum BootStep {
    /// "Starting the server…": the data folder, the listening socket, the database.
    Server,
    /// "Loading plugins…": reading every plugin folder's manifest (with a count).
    Plugins,
    /// "Opening your workspace…": the Activity log, the plugins added to each workspace,
    /// interrupted turns. No workspace is made: a first start has none.
    Workspace,
}

/// Why a start failed, for the shell to choose its words and the app whether to try again.
/// Serialized in kebab-case (`"port-in-use"`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum FailureKind {
    /// The port asked for (`--port`) is taken.
    PortInUse,
    /// The data folder cannot be made or written.
    DataFolder,
    /// The database cannot be opened (locked by another Papote, damaged, newer).
    Database,
    /// The server's executable is not where the app looks.
    MissingServer,
    /// A system component the server needs is missing (Windows: it ended with
    /// `STATUS_DLL_NOT_FOUND`), so it stops before it says anything.
    MissingComponent,
    /// The OS refused to start the server.
    CouldNotStart,
    /// The server speaks another API than the app.
    ApiMismatch,
    /// The server printed something other than its start-up lines.
    BadOutput,
    /// The server did not become ready in time.
    TimedOut,
    /// The server stopped on its own (before or after it was ready).
    Crashed,
    /// Anything else the server reported.
    Other,
}

impl FailureKind {
    /// Whether starting again at once would only fail the same way: then the app gives up at
    /// once instead of going through its restart delays, and waits for Retry.
    pub fn permanent(self) -> bool {
        matches!(
            self,
            FailureKind::PortInUse
                | FailureKind::DataFolder
                | FailureKind::Database
                | FailureKind::MissingServer
                | FailureKind::MissingComponent
                | FailureKind::ApiMismatch
                | FailureKind::BadOutput
        )
    }
}

/// One start-up line. See the module's documentation for each shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "kebab-case", deny_unknown_fields)]
pub enum BootLine {
    /// The first line: the API version the following lines and the server speak.
    Boot {
        /// The server's API version.
        api: u64,
    },
    /// A step begins; the previous one is done.
    Step {
        /// The step.
        step: BootStep,
    },
    /// How far the current step is: `done` of `total`.
    Progress {
        /// Items done.
        done: u32,
        /// Items in all; at least `done`, at most [`MAX_TOTAL`].
        total: u32,
    },
    /// A line for the details log, under the current step.
    Log {
        /// The line, clean (see [`clean_text`]).
        text: String,
    },
    /// What the current step waits on now, until the next line.
    Waiting {
        /// What is waited on, clean.
        text: String,
    },
    /// The start failed; the server exits next.
    Failed {
        /// What kind of failure.
        kind: FailureKind,
        /// Why, for the person, clean: a clause that reads after "Papote couldn't start:".
        reason: String,
    },
    /// Serving: the last line. Unchanged from before the other lines existed.
    Ready {
        /// The port on 127.0.0.1.
        port: u64,
        /// The server's API version.
        api: u64,
    },
}

impl BootLine {
    /// The line as printed, without its end of line. Text is cleaned first, so it always
    /// reads back through [`parse_line`].
    pub fn to_line(&self) -> String {
        let cleaned = match self {
            BootLine::Log { text } => BootLine::Log {
                text: clean_text(text),
            },
            BootLine::Waiting { text } => BootLine::Waiting {
                text: clean_text(text),
            },
            BootLine::Failed { kind, reason } => BootLine::Failed {
                kind: *kind,
                reason: clean_text(reason),
            },
            other => other.clone(),
        };
        // A plain enum of strings and numbers always serializes.
        serde_json::to_string(&cleaned).unwrap_or_default()
    }
}

/// Characters a start-up text never holds: controls (line breaks included) and the hidden
/// ones (bidirectional controls, zero-width and format characters, `card_text`'s set), which
/// could make a log line read as another.
fn refused_char(c: char) -> bool {
    c.is_control() || crate::card_text::is_hidden(c)
}

/// `text` made printable on one line: refused characters become spaces, runs of spaces one,
/// the ends trimmed, cut to [`MAX_TEXT`] characters (the last being `…`). Never empty.
pub fn clean_text(text: &str) -> String {
    let printable: String = text
        .chars()
        .map(|c| if refused_char(c) { ' ' } else { c })
        .collect();
    let joined = printable.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = crate::card_text::cut(&joined, MAX_TEXT);
    if out.is_empty() {
        out.push('?');
    }
    out
}

/// Why a line is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum LineError {
    /// Longer than [`MAX_LINE`].
    #[error("a line is too long")]
    TooLong,
    /// Not one of the start-up objects.
    #[error("a line is not a start-up line")]
    NotALine,
    /// A text empty, too long, or holding a refused character.
    #[error("a line holds unprintable text")]
    BadText,
    /// `done` over `total`, or `total` over [`MAX_TOTAL`].
    #[error("a progress line does not add up")]
    BadProgress,
}

/// Reads one line, checking its shape and text (not its place in the sequence: see
/// [`Sequence`]).
pub fn parse_line(line: &str) -> Result<BootLine, LineError> {
    if line.len() as u64 > MAX_LINE {
        return Err(LineError::TooLong);
    }
    let parsed: BootLine = serde_json::from_str(line.trim()).map_err(|_| LineError::NotALine)?;
    match &parsed {
        BootLine::Log { text } | BootLine::Waiting { text } => check_text(text)?,
        BootLine::Failed { reason, .. } => check_text(reason)?,
        BootLine::Progress { done, total } if done > total || *total > MAX_TOTAL => {
            return Err(LineError::BadProgress);
        }
        _ => {}
    }
    Ok(parsed)
}

fn check_text(text: &str) -> Result<(), LineError> {
    let ok = !text.trim().is_empty()
        && text.chars().count() <= MAX_TEXT
        && !text.chars().any(refused_char);
    if ok { Ok(()) } else { Err(LineError::BadText) }
}

/// Where a start-up sequence stands after a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Next {
    /// A line to show; read the next one.
    Line(BootLine),
    /// The server is ready on this port: stop reading start-up lines.
    Ready(u16),
    /// The server says it failed: stop reading and wait for it to exit.
    Failed {
        /// What kind.
        kind: FailureKind,
        /// Why, for the person.
        reason: String,
    },
}

/// Why a start-up sequence is refused. Each ends the start.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SequenceError {
    /// A line was refused.
    #[error(transparent)]
    Line(#[from] LineError),
    /// A line other than `boot` or `ready` came first.
    #[error("a line came before the first one")]
    NotStarted,
    /// A second `boot` line.
    #[error("the first line came twice")]
    StartedTwice,
    /// More than [`MAX_LINES`] lines.
    #[error("too many lines before the ready line")]
    TooMany,
    /// The server speaks another API.
    #[error("papote-server speaks API {found}, this app expects {expected}")]
    WrongApi {
        /// What the line said.
        found: u64,
        /// What the reader expects.
        expected: u64,
    },
    /// Port 0 or out of range.
    #[error("papote-server announced an invalid port")]
    BadPort,
}

/// Reads a start-up sequence one line at a time: `boot` first (or `ready` at once), then any
/// of `step`, `progress`, `log`, `waiting`, ended by `ready` or `failed`. The API version is
/// checked on the first line, so the lines of another version are never parsed as these.
#[derive(Debug)]
pub struct Sequence {
    expected_api: u64,
    lines: usize,
    started: bool,
}

impl Sequence {
    /// A sequence expecting API `expected_api`.
    pub fn new(expected_api: u64) -> Self {
        Self {
            expected_api,
            lines: 0,
            started: false,
        }
    }

    /// Reads the next raw line (its end of line may be there).
    pub fn feed(&mut self, raw: &str) -> Result<Next, SequenceError> {
        self.lines += 1;
        if self.lines > MAX_LINES {
            return Err(SequenceError::TooMany);
        }
        let line = parse_line(raw)?;
        match line {
            BootLine::Boot { api } => {
                if self.started {
                    return Err(SequenceError::StartedTwice);
                }
                self.check_api(api)?;
                self.started = true;
                Ok(Next::Line(BootLine::Boot { api }))
            }
            BootLine::Ready { port, api } => {
                self.check_api(api)?;
                match u16::try_from(port) {
                    Ok(port) if port > 0 => Ok(Next::Ready(port)),
                    _ => Err(SequenceError::BadPort),
                }
            }
            _ if !self.started => Err(SequenceError::NotStarted),
            BootLine::Failed { kind, reason } => Ok(Next::Failed { kind, reason }),
            other => Ok(Next::Line(other)),
        }
    }

    fn check_api(&self, found: u64) -> Result<(), SequenceError> {
        if found == self.expected_api {
            Ok(())
        } else {
            Err(SequenceError::WrongApi {
                found,
                expected: self.expected_api,
            })
        }
    }
}

#[cfg(test)]
#[path = "boot_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "boot_hostile.rs"]
mod hostile;
