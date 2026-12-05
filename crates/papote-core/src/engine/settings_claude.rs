//! Claude Code's three limits inside a settings patch (Settings › This workspace), and the
//! limits a segment of a conversation runs under.

use super::{Engine, EngineError};
use crate::claude_limits::{
    CLAUDE_IDLE_MINUTES_RANGE, CLAUDE_MAX_PROCESSES_RANGE, CLAUDE_START_SECONDS_RANGE,
    SegmentLimits,
};
use crate::conversation::{Conversation, SettingsPatch, WorkspaceSettings};
use std::ops::RangeInclusive;

/// Applies the Claude Code fields of `patch` to `settings`. A bad field is `Invalid` and leaves
/// `settings` as it was.
pub(super) fn apply(
    settings: &mut WorkspaceSettings,
    patch: &SettingsPatch,
) -> Result<(), EngineError> {
    let mut next = settings.clone();
    let fields: [(&str, Option<u32>, RangeInclusive<u32>, &mut u32); 3] = [
        (
            "claudeStartSeconds",
            patch.claude_start_seconds,
            CLAUDE_START_SECONDS_RANGE,
            &mut next.claude_start_seconds,
        ),
        (
            "claudeIdleMinutes",
            patch.claude_idle_minutes,
            CLAUDE_IDLE_MINUTES_RANGE,
            &mut next.claude_idle_minutes,
        ),
        (
            "claudeMaxProcesses",
            patch.claude_max_processes,
            CLAUDE_MAX_PROCESSES_RANGE,
            &mut next.claude_max_processes,
        ),
    ];
    for (name, value, range, slot) in fields {
        let Some(v) = value else { continue };
        if !range.contains(&v) {
            return Err(EngineError::Invalid(format!(
                "{name} must be from {} to {}",
                range.start(),
                range.end()
            )));
        }
        *slot = v;
    }
    *settings = next;
    Ok(())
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
            ),
            None => SegmentLimits::default(),
        })
    }
}
