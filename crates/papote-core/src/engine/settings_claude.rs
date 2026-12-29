//! Claude Code's four limits inside a settings patch (Settings › This workspace), and the
//! limits a segment of a conversation runs under.

use super::settings::Ranged;
use super::{Engine, EngineError};
use crate::claude_limits::{
    CLAUDE_IDLE_MINUTES_RANGE, CLAUDE_MAX_MEMORY_MB_RANGE, CLAUDE_MAX_PROCESSES_RANGE,
    CLAUDE_START_SECONDS_RANGE, SegmentLimits,
};
use crate::conversation::{Conversation, SettingsPatch, WorkspaceSettings};

/// Applies the Claude Code fields of `patch` to `settings`. A bad field is `Invalid` and leaves
/// `settings` as it was.
pub(super) fn apply(
    settings: &mut WorkspaceSettings,
    patch: &SettingsPatch,
) -> Result<(), EngineError> {
    let fields: [Ranged<'_>; 4] = [
        (
            "claudeStartSeconds",
            patch.claude_start_seconds,
            CLAUDE_START_SECONDS_RANGE,
            "",
            &mut settings.claude_start_seconds,
        ),
        (
            "claudeIdleMinutes",
            patch.claude_idle_minutes,
            CLAUDE_IDLE_MINUTES_RANGE,
            "",
            &mut settings.claude_idle_minutes,
        ),
        (
            "claudeMaxProcesses",
            patch.claude_max_processes,
            CLAUDE_MAX_PROCESSES_RANGE,
            " (no limit)",
            &mut settings.claude_max_processes,
        ),
        (
            "claudeMaxMemoryMb",
            patch.claude_max_memory_mb,
            CLAUDE_MAX_MEMORY_MB_RANGE,
            "",
            &mut settings.claude_max_memory_mb,
        ),
    ];
    super::settings::apply_ranged(fields)
}

impl Engine {
    /// The limits a Claude Code segment of `conv` runs under: its workspace's settings, the
    /// defaults for a conversation outside any workspace.
    pub(super) async fn segment_limits(
        &self,
        conv: &Conversation,
    ) -> Result<SegmentLimits, EngineError> {
        let Some(slug) = &conv.workspace else {
            return Ok(SegmentLimits::default());
        };
        Ok(match self.ports.store.workspace(slug).await? {
            Some(w) => SegmentLimits::new(
                w.settings.claude_start_seconds,
                w.settings.claude_idle_minutes,
                w.settings.claude_max_processes,
                w.settings.claude_max_memory_mb,
            ),
            None => SegmentLimits::default(),
        })
    }
}
