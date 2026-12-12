//! Claude Code's four limits: how long a `claude` process may take to start, how long it may be
//! silent, how many run at once, and how much memory one's process tree may hold. Settings of a
//! workspace (`claudeStartSeconds`, `claudeIdleMinutes`, `claudeMaxProcesses`,
//! `claudeMaxMemoryMb`), handed to the provider with each segment.

use std::ops::RangeInclusive;
use std::time::Duration;

/// Allowed values of `claudeStartSeconds`: 5 s to 10 min.
pub const CLAUDE_START_SECONDS_RANGE: RangeInclusive<u32> = 5..=600;

/// Allowed values of `claudeIdleMinutes`: a minute to 4 hours.
pub const CLAUDE_IDLE_MINUTES_RANGE: RangeInclusive<u32> = 1..=240;

/// Allowed values of `claudeMaxProcesses`: one to sixteen.
pub const CLAUDE_MAX_PROCESSES_RANGE: RangeInclusive<u32> = 1..=16;

/// Allowed values of `claudeMaxMemoryMb`: 512 MB to 32 GB.
pub const CLAUDE_MAX_MEMORY_MB_RANGE: RangeInclusive<u32> = 512..=32_768;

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

/// Default of `claudeMaxMemoryMb`: 4 GB, room for `claude` and the tools it starts, far
/// below the machine's memory once several conversations run.
pub fn default_max_memory_mb() -> u32 {
    4096
}

/// The limits one segment runs under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SegmentLimits {
    /// No `init` within this: the segment fails `provider-unavailable`.
    pub start_timeout: Duration,
    /// No line on stdout for this while no Papote call runs: the segment fails.
    pub idle_timeout: Duration,
    /// Conversations with a process at once; a segment past it waits for a slot. A nested
    /// run shares its caller's slot: the caller's process waits on the call meanwhile.
    pub max_processes: usize,
    /// Bytes the process tree of one segment (`claude` and everything it starts) may hold: past
    /// it the tree is killed and the turn fails. A compaction's process holds the same cap.
    pub max_memory: u64,
}

impl SegmentLimits {
    /// The limits from the settings' numbers (`max_memory_mb` in MiB, as the setting is).
    pub fn new(
        start_seconds: u32,
        idle_minutes: u32,
        max_processes: u32,
        max_memory_mb: u32,
    ) -> Self {
        Self {
            start_timeout: Duration::from_secs(u64::from(start_seconds)),
            idle_timeout: Duration::from_secs(u64::from(idle_minutes) * 60),
            max_processes: usize::try_from(max_processes).unwrap_or(usize::MAX).max(1),
            max_memory: u64::from(max_memory_mb) * 1024 * 1024,
        }
    }
}

impl Default for SegmentLimits {
    /// The defaults: start 60 s, idle 10 min, 4 processes, 4096 MB.
    fn default() -> Self {
        Self::new(
            default_start_seconds(),
            default_idle_minutes(),
            default_max_processes(),
            default_max_memory_mb(),
        )
    }
}
