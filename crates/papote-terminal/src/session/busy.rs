//! Whether a session runs a program in front, as "close while busy" asks before closing it.
//!
//! The process probe ([`papote_process::pty::PtyProbe::foreground`]) answers first: a program
//! it sees is surely running. When it sees none, what that means depends on the platform:
//! - **Unix:** the terminal's foreground group is the shell's own, so the shell is at its
//!   prompt: idle.
//! - **Windows:** the probe sees child processes only. A shell's own command (PowerShell's
//!   `Start-Sleep`, cmd's `pause`) and a WSL session's Linux programs run in no process of the
//!   job, so the screen decides: idle only when the cursor sits right after something that
//!   looks like a shell prompt ([`looks_like_prompt`]); otherwise the core cannot tell.
//!
//! When in doubt the answer is [`Busy::Unknown`], which the Terminal tab treats as a reason to
//! ask: an extra question costs a click, a silent close kills a program.

use super::SessionError;
use papote_process::pty::ForegroundProcess;
use serde::{Serialize, Serializer};

/// Whether the probe sees every program in front, so that seeing none means idle: true on
/// Unix (the terminal's foreground group), false on Windows (child processes only).
pub(super) const SEES_EVERY_PROGRAM: bool = !cfg!(windows);

/// The most cells between a prompt's last character and the cursor (`PS C:\> ` has one).
const MAX_GAP: usize = 2;

/// What the busy check can say of a session. Serialized as `terminal.list_sessions`' `busy`:
/// `true`, `false` or `null` ([`Busy::known`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Busy {
    /// These programs run in front of the shell: closing would stop them.
    Running(Vec<ForegroundProcess>),
    /// Surely idle: the shell is at its prompt, or the program has ended.
    Idle,
    /// The core cannot tell: the probe failed, or it saw no program but the screen does not
    /// show the shell back at its prompt (a shell's own command, a WSL program, a full-screen
    /// program). Ask before closing.
    Unknown,
}

impl Busy {
    /// `Some(true)` running, `Some(false)` idle, `None` unknown.
    pub fn known(&self) -> Option<bool> {
        match self {
            Self::Running(_) => Some(true),
            Self::Idle => Some(false),
            Self::Unknown => None,
        }
    }

    /// The rule. `found` is the probe's answer, taken **before** the screen: a program that
    /// starts after the probe has usually echoed its command line by the time `before_cursor`
    /// reads the screen, which then costs an extra question rather than a silent close. This is
    /// best effort: nothing waits for the echo to reach the emulator, so a command sent just
    /// before the check can still find the old prompt and read as idle.
    /// `before_cursor` gives the text of the cursor's line up to the cursor, `None` when no
    /// prompt can be read there ([`crate::emulator::Emulator::before_cursor`]); it is read only
    /// when the probe cannot answer alone.
    pub(super) fn judge(
        found: Result<Vec<ForegroundProcess>, SessionError>,
        before_cursor: impl FnOnce() -> Option<String>,
        sees_every_program: bool,
    ) -> Self {
        match found {
            Err(_) => Self::Unknown,
            Ok(found) if !found.is_empty() => Self::Running(found),
            Ok(_) if sees_every_program => Self::Idle,
            Ok(_) => match before_cursor() {
                Some(line) if looks_like_prompt(&line) => Self::Idle,
                _ => Self::Unknown,
            },
        }
    }
}

impl Serialize for Busy {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.known().serialize(serializer)
    }
}

/// Whether `before` (a line's text up to the cursor) ends with a shell's prompt, the cursor
/// right after it or a space or two further: `PS C:\x> `, `C:\x>`, `user@host:~$ `, `root#`,
/// `host%`, `❯ `, a two-line prompt's `$ `. Strict on purpose: a REPL's (`>>> `, `> `), a
/// continuation (`>> `), a progress count (`45%`), text typed after the prompt and an empty
/// line are not prompts, and the session then reads as unknown.
pub(crate) fn looks_like_prompt(before: &str) -> bool {
    let line = before.trim_end_matches(' ');
    if before.len() - line.len() > MAX_GAP {
        return false;
    }
    let mut chars = line.chars().rev();
    let Some(last) = chars.next() else {
        return false;
    };
    let previous = chars.next();
    match last {
        '>' => powershell_prompt(line) || cmd_prompt(line),
        // `user@host:~$`, `bash-5.2$`, `root#`, a bare `$`; not `echo $`, `####`, psql's `=#`.
        '$' | '#' => previous.is_none_or(|p| !p.is_whitespace() && p != last && p != '='),
        // zsh's `host%` and `~ %`; not a count (`45%`, `45 %`).
        '%' => !line[..line.len() - 1]
            .trim_end()
            .ends_with(|c: char| c.is_ascii_digit()),
        '❯' => true,
        _ => false,
    }
}

/// `PS <path>>`, PowerShell's default (`>>`… in a nested prompt).
fn powershell_prompt(line: &str) -> bool {
    line.strip_prefix("PS ")
        .map(|rest| rest.trim_end_matches('>'))
        .is_some_and(|path| !path.trim().is_empty())
}

/// `C:\x>` or `\\server\share>`, cmd's default: one `>`, after a path.
fn cmd_prompt(line: &str) -> bool {
    let Some(path) = line.strip_suffix('>') else {
        return false;
    };
    let drive = path.as_bytes();
    let on_drive = drive.len() >= 3 && drive[0].is_ascii_alphabetic() && &drive[1..3] == b":\\";
    (on_drive || path.starts_with(r"\\")) && !path.ends_with('>')
}

#[cfg(test)]
#[path = "busy_tests.rs"]
mod tests;
