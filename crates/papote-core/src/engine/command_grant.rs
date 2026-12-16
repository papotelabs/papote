//! The command tool from the engine's side, beyond its checks: the hosts **Allow once** lent it
//! for a turn, the programs it found for a conversation, and the panel reading a saved output.
//! Papote keeps no grant of its own (spec: Approval levels per workspace).

use super::{Engine, EngineError};
use crate::command::CommandPorts;
use crate::command::output::{OutputId, SavedOutput};
use crate::ids::{ConversationId, RunId};
use crate::not_found::NotFoundReason;
use crate::plugin::refused::Addition;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use ts_rs::TS;

/// Most lines one `conversation.output` returns.
pub const OUTPUT_PAGE_LINES: usize = 5_000;

/// What **Allow once** lent the core in one turn: network entries (`https://host`), which the
/// run's proxy credential lets through even where the level would ask.
#[derive(Debug, Default)]
pub(super) struct CoreLent {
    /// Network entries.
    pub hosts: Vec<String>,
}

/// Lines of a saved output, for the panel (`conversation.output`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct OutputPage {
    /// The output.
    pub output: OutputId,
    /// What ran.
    pub argv: Vec<String>,
    /// The real exit code; `null` on a timeout.
    pub exit_code: Option<i32>,
    /// Lines in the whole output.
    #[ts(type = "number")]
    pub total_lines: u64,
    /// The first line given, 1-based (1 for an empty output).
    #[ts(type = "number")]
    pub from: u64,
    /// The last line given (0 for an empty output).
    #[ts(type = "number")]
    pub to: u64,
    /// Lines `from` to `to`, joined with `\n`, unnumbered.
    pub text: String,
}

impl Engine {
    pub(super) fn command_ports(&self) -> Result<Arc<CommandPorts>, EngineError> {
        self.commands
            .clone()
            .ok_or_else(|| EngineError::Conflict("commands are not available here".into()))
    }

    /// What **Allow once** lent the core for `turn`.
    pub(super) fn core_lent(&self, turn: &RunId) -> CoreLent {
        let mut out = CoreLent::default();
        for lent in self.permits().core_lent(turn) {
            if let (Addition::Network(host), _) = lent {
                out.hosts.push(host);
            }
        }
        out
    }

    /// Lines `from..=to` (1-based; absent: from the first, to the last) of output `id` of
    /// `conversation`, at most [`OUTPUT_PAGE_LINES`].
    pub async fn read_output(
        &self,
        conversation: &ConversationId,
        id: &OutputId,
        from: Option<u64>,
        to: Option<u64>,
    ) -> Result<OutputPage, EngineError> {
        self.conversation(conversation).await?;
        let ports = self.command_ports()?;
        let saved: SavedOutput = ports
            .outputs
            .output(conversation, id)
            .await?
            .ok_or_else(|| EngineError::not_found(NotFoundReason::UnknownOutput, id.as_str()))?;
        if saved.removed {
            return Err(EngineError::not_found(
                NotFoundReason::OutputRemoved,
                crate::command::output::removed_message(id),
            ));
        }
        let lines: Vec<&str> = saved.text.lines().collect();
        let total = lines.len() as u64;
        let from = from.unwrap_or(1).max(1);
        if total > 0 && from > total {
            return Err(EngineError::Invalid(format!(
                "range outside the output: it has {total} lines"
            )));
        }
        let to = to
            .unwrap_or(total)
            .min(total)
            .min(from.saturating_add(OUTPUT_PAGE_LINES as u64 - 1));
        let text = if total == 0 || to < from {
            String::new()
        } else {
            lines[(from - 1) as usize..to as usize].join("\n")
        };
        Ok(OutputPage {
            output: saved.id,
            argv: saved.argv,
            exit_code: saved.exit_code,
            total_lines: total,
            from,
            to: if total == 0 { 0 } else { to },
            text,
        })
    }
}
