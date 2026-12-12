//! A job's findings while it runs, and its result once it ends (wiki: Security plugin › Storage):
//! findings deduplicated by id as they come, at most [`COLLECT_MAX`] held (the worst kept), and the
//! result written to `results/<scanner>.json`. Split from `jobs.rs`.

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{MAX_FINDINGS, Running};
use crate::parsers;
use crate::report::{Issue, severity_rank};

/// The most findings a running job holds: past it, the worst [`MAX_FINDINGS`] are kept and the
/// rest dropped, so a scanner reporting 100 000 results never holds them all, nor sorts them in a tick.
pub const COLLECT_MAX: usize = 4 * MAX_FINDINGS;

/// How a job ended.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum KeptState {
    Done,
    Failed,
    Interrupted,
    Stopped,
}

impl KeptState {
    pub fn word(self) -> &'static str {
        match self {
            KeptState::Done => "done",
            KeptState::Failed => "failed",
            KeptState::Interrupted => "interrupted",
            KeptState::Stopped => "stopped",
        }
    }
}

/// A finished job, as kept on disk.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Kept {
    pub state: KeptState,
    /// The commit it ran at; empty with no commit yet.
    pub commit: String,
    pub started_at: u64,
    pub finished_at: u64,
    pub findings: Vec<Issue>,
    pub truncated: bool,
    pub notes: Vec<String>,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
    /// `docker` when it ran as its image.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
}

/// A running job's file: enough to tell it was interrupted.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobFile {
    pub commit: String,
    pub started_at: u64,
}

/// The findings a running job has gathered: one per id, at most [`COLLECT_MAX`].
#[derive(Debug, Default)]
pub struct Gathered {
    pub findings: Vec<Issue>,
    ids: HashSet<String>,
    /// Some were dropped past [`COLLECT_MAX`].
    pub truncated: bool,
}

impl Gathered {
    /// Adds `issue` unless one with its id is held; past [`COLLECT_MAX`], keeps the worst
    /// [`MAX_FINDINGS`].
    pub fn push(&mut self, issue: Issue) {
        if !self.ids.insert(issue.id.clone()) {
            return;
        }
        self.findings.push(issue);
        if self.findings.len() >= COLLECT_MAX {
            worst_first(&mut self.findings);
            self.findings.truncate(MAX_FINDINGS);
            self.truncated = true;
        }
    }

    /// The worst [`MAX_FINDINGS`], worst first, and whether any were left out.
    pub fn take(self) -> (Vec<Issue>, bool) {
        let mut findings = self.findings;
        worst_first(&mut findings);
        let truncated = self.truncated || findings.len() > MAX_FINDINGS;
        findings.truncate(MAX_FINDINGS);
        (findings, truncated)
    }
}

fn worst_first(findings: &mut [Issue]) {
    findings.sort_by_key(|issue| severity_rank(issue.severity.as_deref()));
}

/// Adds a parse to the job: paths under the workspace's host path made relative, notes once each.
pub fn add(job: &mut Running, parsed: parsers::Parsed) {
    add_findings(job, parsed.findings);
    for note in parsed.notes {
        if !job.notes.contains(&note) {
            job.notes.push(note);
        }
    }
}

/// Adds findings to the job, paths under the workspace's host path made relative.
pub fn add_findings(job: &mut Running, findings: Vec<Issue>) {
    for mut issue in findings {
        if let Some(inside) = crate::paths::relative_to(&issue.path, &job.workspace).filter(|inside| !inside.is_empty()) {
            issue.path = inside;
        }
        job.gathered.push(issue);
    }
}

/// A job's result in `state`; `message` says why it failed (it then keeps no finding).
pub fn result_of(job: Running, state: KeptState, message: Option<String>, finished_at: u64) -> Kept {
    let (findings, truncated) = job.gathered.take();
    Kept {
        state,
        commit: job.commit,
        started_at: job.started_at,
        finished_at,
        findings: if message.is_some() { Vec::new() } else { findings },
        truncated,
        notes: group_notes(job.notes),
        message,
        via: job.via_docker.then(|| "docker".to_owned()),
    }
}

/// Notes of the form `{file}: {message}` that share a message become one, naming at most three
/// files and counting the rest; a note of one file, or without a file, stays as it is. The order
/// is that of the first appearance.
pub fn group_notes(notes: Vec<String>) -> Vec<String> {
    let mut groups: Vec<NoteGroup> = Vec::new();
    for note in notes {
        add_note(&mut groups, note);
    }
    groups
        .into_iter()
        .map(|(message, files, note)| match message {
            Some(message) if files.len() > 1 => {
                let shown = files.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
                let more = files.len().saturating_sub(3);
                let rest = if more > 0 { format!(" and {more} more") } else { String::new() };
                format!("{message} ({} files: {shown}{rest})", files.len())
            }
            _ => note,
        })
        .collect()
}

/// (message, files, the note as it was) per distinct message; a lone file keeps its note.
type NoteGroup = (Option<String>, Vec<String>, String);

/// Puts `note` in the group of its message, or starts one.
fn add_note(groups: &mut Vec<NoteGroup>, note: String) {
    let split = note.split_once(": ").filter(|(file, _)| !file.is_empty() && !file.contains(char::is_whitespace));
    match split {
        Some((file, message)) => match groups.iter_mut().find(|(known, _, _)| known.as_deref() == Some(message)) {
            Some((_, files, _)) => {
                if !files.iter().any(|known| known == file) {
                    files.push(file.to_owned());
                }
            }
            None => groups.push((Some(message.to_owned()), vec![file.to_owned()], note.clone())),
        },
        None => {
            if !groups.iter().any(|(message, _, kept)| message.is_none() && *kept == note) {
                groups.push((None, Vec::new(), note));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{COLLECT_MAX, Gathered, MAX_FINDINGS};
    use crate::report::{Issue, IssueKind};

    #[test]
    fn a_flood_of_findings_is_held_bounded_one_per_id_the_worst_kept() {
        let mut gathered = Gathered::default();
        for n in 0..100_000 {
            let mut issue = Issue::new(format!("{n:016x}"), IssueKind::Code, "a.rs".to_owned(), "x".to_owned());
            issue.severity = Some(if n == 99_999 { "critical" } else { "low" }.to_owned());
            gathered.push(issue.clone());
            gathered.push(issue);
            assert!(gathered.findings.len() < COLLECT_MAX);
        }
        let (findings, truncated) = gathered.take();
        assert_eq!(findings.len(), MAX_FINDINGS);
        assert!(truncated);
        assert_eq!(findings[0].severity.as_deref(), Some("critical"));
    }
}
