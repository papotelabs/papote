//! The command tool's limits and the saved outputs' retention inside a settings patch
//! (Settings › This workspace): each field is checked against its range, and the head of a cut
//! result against the result's lines, before any is applied.

use super::EngineError;
use crate::command::settings::*;
use crate::conversation::{SettingsPatch, WorkspaceSettings};
use std::ops::RangeInclusive;

/// Applies the command fields of `patch` to `settings`. A bad field is `Invalid` and leaves
/// `settings` as it was.
pub(super) fn apply(
    settings: &mut WorkspaceSettings,
    patch: &SettingsPatch,
) -> Result<(), EngineError> {
    let mut next = settings.clone();
    let fields: [(&str, Option<u32>, RangeInclusive<u32>, &mut u32); 9] = [
        (
            "commandTimeoutSeconds",
            patch.command_timeout_seconds,
            COMMAND_TIMEOUT_SECONDS_RANGE,
            &mut next.command_timeout_seconds,
        ),
        (
            "commandMaxOutputKib",
            patch.command_max_output_kib,
            COMMAND_MAX_OUTPUT_KIB_RANGE,
            &mut next.command_max_output_kib,
        ),
        (
            "commandResultLines",
            patch.command_result_lines,
            COMMAND_RESULT_LINES_RANGE,
            &mut next.command_result_lines,
        ),
        (
            "commandResultChars",
            patch.command_result_chars,
            COMMAND_RESULT_CHARS_RANGE,
            &mut next.command_result_chars,
        ),
        (
            "commandHeadLines",
            patch.command_head_lines,
            COMMAND_HEAD_LINES_RANGE,
            &mut next.command_head_lines,
        ),
        (
            "commandReadLines",
            patch.command_read_lines,
            COMMAND_READ_LINES_RANGE,
            &mut next.command_read_lines,
        ),
        (
            "commandTrimLines",
            patch.command_trim_lines,
            COMMAND_TRIM_LINES_RANGE,
            &mut next.command_trim_lines,
        ),
        (
            "commandOutputsKeepDays",
            patch.command_outputs_keep_days,
            COMMAND_OUTPUTS_KEEP_DAYS_RANGE,
            &mut next.command_outputs_keep_days,
        ),
        (
            "commandOutputsMaxMib",
            patch.command_outputs_max_mib,
            COMMAND_OUTPUTS_MAX_MIB_RANGE,
            &mut next.command_outputs_max_mib,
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
    check_head(next.command_head_lines, next.command_result_lines).map_err(EngineError::Invalid)?;
    *settings = next;
    Ok(())
}
