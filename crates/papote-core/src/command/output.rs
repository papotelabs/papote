//! Saved command output (wiki: Token savings › 2. Trimmed runs and logs, Rules): the full output
//! of every `papote.run_trimmed` run is saved under an output id **before** `rtk` sees it, so
//! nothing a compaction or a cut drops is lost; `papote.read_output` and the panel read it back
//! by id and line range, and `papote.trim_log` picks its error lines.
//!
//! An id is `out_<n>`, numbered per conversation from 1 by the store; a read names the
//! conversation too, so one conversation never reads another's output.

use crate::conversation::WorkspaceSettings;
use crate::ids::{ConversationId, WorkspaceSlug};
use crate::store::StoreError;
use crate::time::Timestamp;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use std::fmt;
use ts_rs::TS;

/// An output id, `out_<n>` with `n` ≥ 1.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, TS)]
#[ts(export)]
pub struct OutputId(String);

impl OutputId {
    /// The id numbered `n` (≥ 1).
    pub fn numbered(n: u64) -> Self {
        Self(format!("out_{}", n.max(1)))
    }

    /// Reads `out_<n>`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let n = text
            .strip_prefix("out_")
            .filter(|d| !d.is_empty() && d.len() <= 18 && d.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|d| d.parse::<u64>().ok())
            .filter(|n| *n >= 1);
        match n {
            Some(_) => Ok(Self(text.to_owned())),
            None => Err(format!("{text:?} is not an output id (out_<n>)")),
        }
    }

    /// Its number.
    pub fn number(&self) -> u64 {
        self.0[4..].parse().unwrap_or(0)
    }

    /// The id as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for OutputId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for OutputId {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Self::parse(&s).map_err(serde::de::Error::custom)
    }
}

/// One saved output: what the command printed, whole as kept (standard output, then standard
/// error under a line of its own), with what ran.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct SavedOutput {
    /// Its id in the conversation.
    pub id: OutputId,
    /// The conversation it belongs to.
    pub conversation: ConversationId,
    /// The program and its arguments, as run.
    pub argv: Vec<String>,
    /// The real exit code; `null` when the timeout killed it (or the OS gave none).
    pub exit_code: Option<i32>,
    /// The text, lines separated by `\n`; empty once the output was removed by retention.
    pub text: String,
    /// Whether retention removed the text (older than the workspace's `commandOutputsKeepDays`,
    /// or past `commandOutputsMaxMib`). The id, `argv` and `exit_code` are kept, so ids are
    /// never reused. Rows saved before it existed load `false`.
    #[serde(default)]
    pub removed: bool,
}

/// What a read of the removed output `id` is told.
pub fn removed_message(id: &OutputId) -> String {
    format!(
        "{id}: this output was removed by retention (it was older than the workspace keeps, or past its size bound)"
    )
}

/// An output to save; the store numbers it.
#[derive(Debug, Clone, PartialEq)]
pub struct NewOutput {
    /// The conversation.
    pub conversation: ConversationId,
    /// What ran.
    pub argv: Vec<String>,
    /// The real exit code, `None` on a timeout.
    pub exit_code: Option<i32>,
    /// The text.
    pub text: String,
}

/// Where outputs are saved: SQLite in `papote-store-sqlite`, in memory in the fakes.
#[async_trait]
pub trait OutputStore: Send + Sync {
    /// Saves `output` under the conversation's next number and returns its id.
    async fn save_output(&self, output: NewOutput) -> Result<OutputId, StoreError>;
    /// The output `id` of `conversation`; `None` when it has none by that id.
    async fn output(
        &self,
        conversation: &ConversationId,
        id: &OutputId,
    ) -> Result<Option<SavedOutput>, StoreError>;
    /// Applies a workspace's retention to the outputs of its conversations: the text of those
    /// saved before `before` goes, then of the oldest ones until what is kept is at most
    /// `max_bytes` (the newest stays even if it alone passes it). A removed output keeps its row (id, `argv`, exit code) and reads as
    /// [`SavedOutput::removed`]. Returns how many outputs were removed now; cheap when none.
    async fn prune_outputs(
        &self,
        workspace: &WorkspaceSlug,
        before: Timestamp,
        max_bytes: u64,
    ) -> Result<u64, StoreError>;
}

/// How much of a workspace's saved outputs is kept, from its settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutputRetention {
    /// Outputs saved before `now - keep_days` go.
    pub keep_days: u32,
    /// At most this many bytes of text stay, the newest first.
    pub max_bytes: u64,
}

impl OutputRetention {
    /// The retention a workspace's settings name.
    pub fn of(settings: &WorkspaceSettings) -> Self {
        Self {
            keep_days: settings.command_outputs_keep_days,
            max_bytes: u64::from(settings.command_outputs_max_mib) * 1024 * 1024,
        }
    }

    /// The date before which outputs go, `now` being `now`.
    pub fn cutoff(&self, now: Timestamp) -> Timestamp {
        const DAY_MS: i64 = 24 * 60 * 60 * 1_000;
        Timestamp(
            now.0
                .saturating_sub(i64::from(self.keep_days).saturating_mul(DAY_MS)),
        )
    }

    /// Applies it to `workspace`'s outputs in `outputs`, `now` being `now`.
    pub async fn apply(
        &self,
        outputs: &dyn OutputStore,
        workspace: &WorkspaceSlug,
        now: Timestamp,
    ) -> Result<u64, StoreError> {
        outputs
            .prune_outputs(workspace, self.cutoff(now), self.max_bytes)
            .await
    }
}

/// Lines `from..=to` (1-based) of `text`, at most `max` of them, each prefixed with its number;
/// the error text when the range is outside the text. A longer range returns the first `max`
/// lines and says where to continue.
pub fn read_lines(text: &str, from: usize, to: usize, max: usize) -> Result<String, String> {
    let lines: Vec<&str> = text.lines().collect();
    let total = lines.len();
    if from == 0 || to < from || from > total {
        return Err(format!("range outside the output: it has {total} lines"));
    }
    let last = to.min(total).min(from + max.max(1) - 1);
    let mut out: Vec<String> = (from..=last)
        .map(|n| format!("{n}: {}", lines[n - 1]))
        .collect();
    if last < to.min(total) {
        out.push(format!(
            "[{max} lines at most per read: continue from line {}]",
            last + 1
        ));
    }
    Ok(out.join("\n"))
}

/// Words that mark an error line (case-insensitive), for `papote.trim_log`.
const ERROR_WORDS: [&str; 7] = [
    "error",
    "fail",
    "panic",
    "fatal",
    "exception",
    "traceback",
    "denied",
];

/// The error lines of `text`, numbered as in the whole text, at most `max`; then how many
/// error lines were left out, and the line count, so `papote.read_output` can fetch context.
pub fn trim_log(text: &str, max: usize) -> String {
    let total = text.lines().count();
    let errors: Vec<String> = text
        .lines()
        .enumerate()
        .filter(|(_, line)| {
            let lower = line.to_lowercase();
            ERROR_WORDS.iter().any(|w| lower.contains(w))
        })
        .map(|(i, line)| format!("{}: {line}", i + 1))
        .collect();
    if errors.is_empty() {
        return format!("No error lines found in {total} lines.");
    }
    let shown = errors.len().min(max.max(1));
    let mut out = vec![format!(
        "{} error lines of {total} lines{}",
        errors.len(),
        if shown < errors.len() {
            format!(
                ", the first {shown} shown, {} left out",
                errors.len() - shown
            )
        } else {
            String::new()
        }
    )];
    out.extend(errors.into_iter().take(shown));
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_read_and_write() {
        assert_eq!(OutputId::numbered(12).as_str(), "out_12");
        assert_eq!(OutputId::parse("out_3").unwrap().number(), 3);
        for bad in ["out_", "out_0", "out_x", "o_1", "out_-1", "out_1 "] {
            assert!(OutputId::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn reads_are_numbered_capped_and_checked() {
        let text = (1..=10)
            .map(|n| format!("l{n}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(read_lines(&text, 2, 3, 400).unwrap(), "2: l2\n3: l3");
        let capped = read_lines(&text, 1, 10, 4).unwrap();
        assert!(capped.starts_with("1: l1\n2: l2\n3: l3\n4: l4\n"));
        assert!(capped.ends_with("continue from line 5]"));
        assert_eq!(read_lines(&text, 9, 99, 400).unwrap(), "9: l9\n10: l10");
        for (from, to) in [(0, 1), (11, 12), (5, 4)] {
            assert_eq!(
                read_lines(&text, from, to, 400),
                Err("range outside the output: it has 10 lines".into())
            );
        }
    }

    #[test]
    fn trim_log_keeps_error_lines_with_their_numbers() {
        let text = "ok\nerror[E0308]: mismatched\nok\nthread 'x' panicked\nFAILED a\n";
        let out = trim_log(text, 2);
        assert_eq!(
            out,
            "3 error lines of 5 lines, the first 2 shown, 1 left out\n\
             2: error[E0308]: mismatched\n4: thread 'x' panicked"
        );
        assert_eq!(
            trim_log("all good\n", 10),
            "No error lines found in 1 lines."
        );
    }
}
