//! A hint for a failed `papote.run_trimmed` run whose output says a program it started by name
//! was not found (`gh` looking for `git`, `pnpm` for `node`). A command runs with a `PATH`
//! holding its own program's folder, then those of the programs the conversation already ran
//! (`engine::command`), so such a program is found only once the conversation ran it itself.
//! The hint says so; the rule itself does not change here.
//!
//! The output is untrusted: the only part of it a hint holds is a program name that passes
//! [`check_program_name`] and a strict shape ([`clean_name`]). Each known wording is found by a
//! plain search for a fixed marker, then a bounded look at the same line around it, so reading
//! stays linear in the output's size.

use super::input::check_program_name;
use crate::plugin::permissions::HostOs;

/// The longest program name a hint repeats.
const NAME_MAX: usize = 64;
/// How far before a marker, in bytes, its prefix and name are looked for (within its line).
const LOOK_BACK: usize = 160;

/// What a wording gave: a name as printed (not yet checked), or none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Found<'a> {
    Named(&'a str),
    Nameless,
}

/// A known wording: its fixed marker, and what the text before and after it on its line gives
/// (`None`: not this wording after all).
struct Wording {
    marker: &'static str,
    read: for<'a> fn(&'a str, &'a str) -> Option<Found<'a>>,
}

const WORDINGS: &[Wording] = &[
    // cmd.exe: `'X' is not recognized as an internal or external command`;
    // PowerShell: `The term 'X' is not recognized as the name of a cmdlet…`.
    Wording {
        marker: "' is not recognized as",
        read: not_recognized,
    },
    // gh: `unable to find git executable in PATH`.
    Wording {
        marker: " executable in PATH",
        read: |before, _| after_prefix(before, "unable to find "),
    },
    // Rust's spawn through papote-process: `could not start X: program not found`, or bare.
    Wording {
        marker: "program not found",
        read: program_not_found,
    },
    // Node: `spawn X ENOENT`, `spawnSync X ENOENT`.
    Wording {
        marker: " ENOENT",
        read: |before, _| spawn_enoent(before),
    },
    // This repository's scripts/prepush: `X was not found on PATH`.
    Wording {
        marker: " was not found on PATH",
        read: |before, _| last_word(before).map(Found::Named),
    },
    // POSIX shells: `bash: X: command not found`; zsh: `zsh: command not found: X`.
    Wording {
        marker: ": command not found",
        read: |before, after| match after.strip_prefix(": ") {
            Some(name) => Some(Found::Named(name.trim_end())),
            None => last_word(before).map(Found::Named),
        },
    },
    // dash: `sh: 1: X: not found`.
    Wording {
        marker: ": not found",
        read: |before, _| dash_not_found(before),
    },
    // Go: `exec: "X": executable file not found in $PATH`.
    Wording {
        marker: "\": executable file not found in",
        read: |before, _| after_prefix(before, "exec: \""),
    },
    // env: `env: node: No such file or directory`, also with the name quoted.
    Wording {
        marker: ": No such file or directory",
        read: |before, _| env_missing(before),
    },
];

/// The hint line for `plain` (a failed run's whole output, colour codes removed), or `None`
/// when it names no program missing. `already_run` says whether a name is a program this
/// conversation ran: a match naming one is passed over, as the hint would be wrong for it.
/// At most one hint: the earliest match in the output that is not passed over.
pub fn missing_program_hint(plain: &str, already_run: impl Fn(&str) -> bool) -> Option<String> {
    let mut best: Option<(usize, Option<&str>)> = None;
    for wording in WORDINGS {
        for (at, _) in plain.match_indices(wording.marker) {
            if best.is_some_and(|(b, _)| b <= at) {
                break;
            }
            let Some(found) = read_at(plain, at, wording) else {
                continue;
            };
            let name = match found {
                Found::Named(raw) => clean_name(raw),
                Found::Nameless => None,
            };
            if name.is_some_and(&already_run) {
                continue;
            }
            best = Some((at, name));
            break;
        }
    }
    best.map(|(_, name)| hint_text(name))
}

/// The hint's one line, naming `name` when there is one.
fn hint_text(name: Option<&str>) -> String {
    const RULE: &str = "Such a program is found by name only once this conversation has run it:";
    match name {
        Some(n) => format!(
            "Hint: `{n}` may not have been found by a program this command started. {RULE} run \
             it once (for instance `{n} --version`), then this command again."
        ),
        None => format!(
            "Hint: a program this command started by name may not have been found. {RULE} run \
             it once (for instance `git --version`), then this command again."
        ),
    }
}

/// Whether program names `a` and `b` are the same as `os` finds them: case aside on Windows,
/// and a trailing `.exe` or `.cmd` ignored.
pub fn same_program(a: &str, b: &str, os: HostOs) -> bool {
    let (a, b) = (stem(a), stem(b));
    match os {
        HostOs::Windows => a.eq_ignore_ascii_case(b),
        HostOs::Unix => a == b,
    }
}

fn stem(name: &str) -> &str {
    let cut = name
        .len()
        .checked_sub(4)
        .filter(|&at| name.is_char_boundary(at));
    match cut.map(|at| (at, &name[at..])) {
        Some((at, ext)) if ext.eq_ignore_ascii_case(".exe") || ext.eq_ignore_ascii_case(".cmd") => {
            &name[..at]
        }
        _ => name,
    }
}

/// `raw` when it is a name a hint may repeat: a bare program name of ASCII letters, digits,
/// `.`, `_`, `+` and `-`, starting with a letter or digit, at most [`NAME_MAX`] long.
fn clean_name(raw: &str) -> Option<&str> {
    let first = raw.chars().next()?;
    let shaped = raw.len() <= NAME_MAX
        && first.is_ascii_alphanumeric()
        && raw
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'));
    (shaped && check_program_name(raw).is_ok()).then_some(raw)
}

/// `wording` read at `at`, with the text of its line before the marker (at most
/// [`LOOK_BACK`] bytes) and after it (the same bound).
fn read_at<'a>(plain: &'a str, at: usize, wording: &Wording) -> Option<Found<'a>> {
    let end = at + wording.marker.len();
    let mut from = at.saturating_sub(LOOK_BACK);
    while !plain.is_char_boundary(from) {
        from += 1;
    }
    let before = &plain[from..at];
    let before = before.rsplit(['\n', '\r']).next().unwrap_or(before);
    let mut to = (end + LOOK_BACK).min(plain.len());
    while !plain.is_char_boundary(to) {
        to -= 1;
    }
    let after = &plain[end..to];
    let after = after.split(['\n', '\r']).next().unwrap_or(after);
    (wording.read)(before, after)
}

/// The word that ends `before` (after its last space or tab), when it is not empty.
fn last_word(before: &str) -> Option<&str> {
    let word = before.rsplit([' ', '\t']).next()?;
    (!word.is_empty()).then_some(word)
}

/// What follows the last `prefix` in `before`, as the name.
fn after_prefix<'a>(before: &'a str, prefix: &str) -> Option<Found<'a>> {
    let at = before.rfind(prefix)?;
    Some(Found::Named(&before[at + prefix.len()..]))
}

fn not_recognized<'a>(before: &'a str, after: &str) -> Option<Found<'a>> {
    let quote = before.rfind('\'')?;
    let cmd = after.starts_with(" an internal or external command");
    let powershell = before[..quote].ends_with("The term ");
    (cmd || powershell).then(|| Found::Named(&before[quote + 1..]))
}

fn program_not_found<'a>(before: &'a str, _after: &str) -> Option<Found<'a>> {
    if before.ends_with(|c: char| c.is_alphanumeric() || c == '_') {
        return None; // `myprogram not found` is another message.
    }
    let named = before
        .strip_suffix(": ")
        .and_then(|rest| rest.rfind("could not start ").map(|at| (rest, at)))
        .map(|(rest, at)| &rest[at + "could not start ".len()..]);
    Some(named.map_or(Found::Nameless, Found::Named))
}

fn spawn_enoent(before: &str) -> Option<Found<'_>> {
    let (rest, name) = before.rsplit_once(' ')?;
    let verb = rest.rsplit([' ', '\t']).next()?;
    matches!(verb, "spawn" | "spawnSync").then_some(Found::Named(name))
}

fn dash_not_found(before: &str) -> Option<Found<'_>> {
    let (rest, name) = before.rsplit_once(": ")?;
    let (shell, line) = rest.rsplit_once(": ")?;
    let numbered = !line.is_empty() && line.bytes().all(|b| b.is_ascii_digit());
    (numbered && ends_with_word(shell, "sh")).then_some(Found::Named(name))
}

fn env_missing(before: &str) -> Option<Found<'_>> {
    let (rest, quoted) = before.rsplit_once(": ")?;
    if !ends_with_word(rest, "env") {
        return None;
    }
    let pairs = [("'", "'"), ("\"", "\""), ("\u{2018}", "\u{2019}")];
    let name = pairs
        .iter()
        .find_map(|(open, close)| quoted.strip_prefix(open)?.strip_suffix(close))
        .unwrap_or(quoted);
    Some(Found::Named(name))
}

/// Whether `text` ends with `word` as a whole word (after nothing, a space or a `/`).
fn ends_with_word(text: &str, word: &str) -> bool {
    text.strip_suffix(word)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with([' ', '\t', '/', '\\']))
}

#[cfg(test)]
#[path = "missing_tests.rs"]
mod tests;
