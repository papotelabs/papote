//! The instructions each model call was given, as the teacher's transcript writes them
//! ([`crate::message::Message::prompt_sources`]): the files at a turn's first call, then a line
//! only at a call whose instructions changed from the turn's call before, naming what changed.
//! Fingerprints are cut to [`crate::prompt_sources::SHORT_DIGITS`] hex digits, enough for
//! `git log --all --find-object`. Messages saved before the record existed have none: no line.

use crate::message::Message;
use crate::prompt_sources::{PromptSource, PromptSources, short};
use std::collections::BTreeMap;

/// The line to write under each message that has one, by the message's index: its turn's first
/// record whole, then each record that differs from its turn's one before.
pub(super) fn prompt_lines(messages: &[Message]) -> BTreeMap<usize, String> {
    let mut last: BTreeMap<&str, &PromptSources> = BTreeMap::new();
    let mut lines = BTreeMap::new();
    for (i, m) in messages.iter().enumerate() {
        let Some(now) = &m.prompt_sources else {
            continue;
        };
        let line = match last.insert(m.turn_id.as_str(), now) {
            None => Some(whole(now)),
            Some(before) if before == now => None,
            Some(before) => Some(changed(before, now)),
        };
        if let Some(line) = line {
            lines.insert(i, line);
        }
    }
    lines
}

/// `[instructions (prompt <fp>): <kind> <path> (<origin>) <fp>; …]`.
fn whole(record: &PromptSources) -> String {
    let files: Vec<String> = record.sources.iter().map(entry).collect();
    format!(
        "[instructions (prompt {}): {}]",
        short(&record.fingerprint),
        files.join("; ")
    )
}

/// `[instructions changed (prompt <fp>): …]`, each entry that changed by its kind: added,
/// removed, another file, or the same file with other text. When no file changed, the parts
/// Papote writes from data did.
fn changed(before: &PromptSources, now: &PromptSources) -> String {
    let mut said = Vec::new();
    for new in &now.sources {
        match before.sources.iter().find(|b| b.kind == new.kind) {
            None => said.push(format!("{} added", entry(new))),
            Some(old) if old == new => {}
            Some(old) if old.path == new.path && old.origin == new.origin => said.push(format!(
                "{} {} edited: {} → {}",
                new.kind.name(),
                path(new),
                short(&old.fingerprint),
                short(&new.fingerprint)
            )),
            Some(old) => said.push(format!("{} (was {})", entry(new), entry(old))),
        }
    }
    for old in &before.sources {
        if !now.sources.iter().any(|n| n.kind == old.kind) {
            said.push(format!("{} removed", entry(old)));
        }
    }
    if said.is_empty() {
        said.push("only the parts Papote writes (workspace, plugins, notes, links)".to_owned());
    }
    format!(
        "[instructions changed (prompt {}): {}]",
        short(&now.fingerprint),
        said.join("; ")
    )
}

/// `<kind> <path> (<origin>) <fp>`.
fn entry(source: &PromptSource) -> String {
    format!(
        "{} {} ({}) {}",
        source.kind.name(),
        path(source),
        source.origin_text(),
        short(&source.fingerprint)
    )
}

/// The path on one line, the data wrap's markers defused: a file name is the workspace's or a
/// plugin's words, never Papote's.
fn path(source: &PromptSource) -> String {
    let one_line = source.path.split_whitespace().collect::<Vec<_>>().join(" ");
    super::as_data(&one_line)
}

#[cfg(test)]
#[path = "transcript_prompt_tests.rs"]
mod tests;
