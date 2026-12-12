//! The command tool's limits as workspace settings (wiki: Design principles › Limits are
//! settings): the allowed range and the default of each field of
//! [`WorkspaceSettings`] that bounds `papote.run_trimmed`, `papote.read_output` and
//! `papote.trim_log`, and the retention of saved outputs. The defaults are the values the
//! limits had as constants.

use super::CommandLimits;
use crate::conversation::WorkspaceSettings;
use std::ops::RangeInclusive;
use std::time::Duration;

/// Allowed [`WorkspaceSettings::command_timeout_seconds`].
pub const COMMAND_TIMEOUT_SECONDS_RANGE: RangeInclusive<u32> = 5..=3_600;
/// Allowed [`WorkspaceSettings::command_max_output_kib`]: 64 KiB to 64 MiB.
pub const COMMAND_MAX_OUTPUT_KIB_RANGE: RangeInclusive<u32> = 64..=65_536;
/// Allowed [`WorkspaceSettings::command_result_lines`].
pub const COMMAND_RESULT_LINES_RANGE: RangeInclusive<u32> = 20..=2_000;
/// Allowed [`WorkspaceSettings::command_result_chars`].
pub const COMMAND_RESULT_CHARS_RANGE: RangeInclusive<u32> = 2_000..=200_000;
/// Allowed [`WorkspaceSettings::command_head_lines`] (and below `command_result_lines`).
pub const COMMAND_HEAD_LINES_RANGE: RangeInclusive<u32> = 1..=1_000;
/// Allowed [`WorkspaceSettings::command_read_lines`].
pub const COMMAND_READ_LINES_RANGE: RangeInclusive<u32> = 20..=5_000;
/// Allowed [`WorkspaceSettings::command_trim_lines`].
pub const COMMAND_TRIM_LINES_RANGE: RangeInclusive<u32> = 10..=1_000;
/// Allowed [`WorkspaceSettings::command_outputs_keep_days`]: a day to ten years.
pub const COMMAND_OUTPUTS_KEEP_DAYS_RANGE: RangeInclusive<u32> = 1..=3_650;
/// Allowed [`WorkspaceSettings::command_outputs_max_mib`]: 10 MiB to 100 GiB.
pub const COMMAND_OUTPUTS_MAX_MIB_RANGE: RangeInclusive<u32> = 10..=102_400;

pub(crate) const fn default_timeout_seconds() -> u32 {
    120
}
pub(crate) const fn default_max_output_kib() -> u32 {
    4 * 1024
}
pub(crate) const fn default_result_lines() -> u32 {
    200
}
pub(crate) const fn default_result_chars() -> u32 {
    30_000
}
pub(crate) const fn default_head_lines() -> u32 {
    60
}
pub(crate) const fn default_read_lines() -> u32 {
    400
}
pub(crate) const fn default_trim_lines() -> u32 {
    100
}
pub(crate) const fn default_outputs_keep_days() -> u32 {
    30
}
pub(crate) const fn default_outputs_max_mib() -> u32 {
    200
}

/// Why `head` and `result` lines do not fit together: the head is cut from the result's lines,
/// so it must leave room for a tail.
pub fn check_head(head: u32, result: u32) -> Result<(), String> {
    if head >= result {
        return Err(format!(
            "commandHeadLines ({head}) must be below commandResultLines ({result})"
        ));
    }
    Ok(())
}

impl CommandLimits {
    /// `base` with the limits a workspace's settings name: the run timeout, the bytes kept per
    /// stream, the result cap, the lines of a read and of `papote.trim_log`. What the settings
    /// do not name (the bytes of a log file read) stays as in `base`. A head that would leave
    /// no tail (settings the engine never saves) is cut to leave one.
    pub fn from_settings(base: &CommandLimits, s: &WorkspaceSettings) -> Self {
        Self::of_settings(s, base.log_bytes)
    }

    /// The limits `s` names, with `log_bytes` for the one no setting names.
    pub(super) fn of_settings(s: &WorkspaceSettings, log_bytes: usize) -> Self {
        let lines = s.command_result_lines as usize;
        Self {
            default_timeout: Duration::from_secs(u64::from(s.command_timeout_seconds)),
            max_output: s.command_max_output_kib as usize * 1024,
            result_lines: lines,
            result_chars: s.command_result_chars as usize,
            head_lines: (s.command_head_lines as usize).min(lines.saturating_sub(1)),
            read_lines: s.command_read_lines as usize,
            trim_lines: s.command_trim_lines as usize,
            log_bytes,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_defaults_are_the_old_constants() {
        let s = WorkspaceSettings::default();
        let l = CommandLimits::default();
        assert_eq!(CommandLimits::from_settings(&l, &s), l);
        assert_eq!(l.default_timeout, Duration::from_secs(120));
        assert_eq!(
            (l.max_output, l.result_lines, l.result_chars, l.head_lines),
            (4 * 1024 * 1024, 200, 30_000, 60)
        );
        assert_eq!(
            (l.read_lines, l.trim_lines, l.log_bytes),
            (400, 100, 8 * 1024 * 1024)
        );
        assert_eq!(
            (s.command_outputs_keep_days, s.command_outputs_max_mib),
            (30, 200)
        );
    }

    #[test]
    fn the_settings_change_the_limits() {
        let s = WorkspaceSettings {
            command_timeout_seconds: 30,
            command_max_output_kib: 64,
            command_result_lines: 50,
            command_result_chars: 5_000,
            command_head_lines: 10,
            command_read_lines: 25,
            command_trim_lines: 12,
            ..Default::default()
        };
        let l = CommandLimits::from_settings(&CommandLimits::default(), &s);
        assert_eq!(l.default_timeout, Duration::from_secs(30));
        assert_eq!(
            (l.max_output, l.result_lines, l.result_chars, l.head_lines),
            (65_536, 50, 5_000, 10)
        );
        assert_eq!((l.read_lines, l.trim_lines), (25, 12));
    }

    #[test]
    fn a_head_needs_a_tail() {
        assert!(check_head(59, 60).is_ok());
        assert!(check_head(60, 60).is_err());
    }
}
