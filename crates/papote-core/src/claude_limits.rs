//! Claude Code's three limits: how long a `claude` process may take to start, how long it may be
//! silent, and how many run at once. Settings of a workspace (`claudeStartSeconds`,
//! `claudeIdleMinutes`, `claudeMaxProcesses`), handed to the provider with each segment.

use std::ops::RangeInclusive;
use std::time::Duration;

/// Allowed values of `claudeStartSeconds`: 5 s to 10 min.
pub const CLAUDE_START_SECONDS_RANGE: RangeInclusive<u32> = 5..=600;

/// Allowed values of `claudeIdleMinutes`: a minute to 4 hours.
pub const CLAUDE_IDLE_MINUTES_RANGE: RangeInclusive<u32> = 1..=240;

/// Allowed values of `claudeMaxProcesses`: one to sixteen.
pub const CLAUDE_MAX_PROCESSES_RANGE: RangeInclusive<u32> = 1..=16;

/// Default of `claudeStartSeconds`.
pub fn default_start_seconds() -> u32 {
    60
}

/// Default of `claudeIdleMinutes`.
pub fn default_idle_minutes() -> u32 {
    10
}

/// Default of `claudeMaxProcesses`.
pub fn default_max_processes() -> u32 {
    4
}

/// The limits one segment runs under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentLimits {
    /// No `init` within this: the segment fails `provider-unavailable`.
    pub start_timeout: Duration,
    /// No line on stdout for this while no Papote call runs: the segment fails.
    pub idle_timeout: Duration,
    /// Processes at once; a segment past it waits for a slot.
    pub max_processes: usize,
}

impl SegmentLimits {
    /// The limits from the settings' numbers.
    pub fn new(start_seconds: u32, idle_minutes: u32, max_processes: u32) -> Self {
        Self {
            start_timeout: Duration::from_secs(u64::from(start_seconds)),
            idle_timeout: Duration::from_secs(u64::from(idle_minutes) * 60),
            max_processes: usize::try_from(max_processes).unwrap_or(usize::MAX).max(1),
        }
    }
}

impl Default for SegmentLimits {
    /// The defaults: start 60 s, idle 10 min, 4 processes.
    fn default() -> Self {
        Self::new(
            default_start_seconds(),
            default_idle_minutes(),
            default_max_processes(),
        )
    }
}
