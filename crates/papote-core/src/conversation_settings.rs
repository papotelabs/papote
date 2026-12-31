//! The settings of a workspace and the patch that changes them: a child of [`super`], which
//! re-exports them.

use crate::command::settings as command;
use crate::workspace_avatar::WorkspaceAvatar;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Settings of a workspace (Settings › This workspace): the per-turn caps, how long the
/// plugins' Activity log is kept, and how long an idle plugin process runs on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export)]
pub struct WorkspaceSettings {
    /// Model calls one turn may make before it pauses on `budget-paused` (`cap: "steps"`).
    /// **0: no cap**; default 0. A workspace made before that default keeps its stored value.
    pub max_steps_per_turn: u32,
    /// What one turn may spend before it pauses on `budget-paused` (`cap: "cost"`), in the
    /// unit of the turn's provider: US dollars on a pay-per-token provider, percent of the
    /// subscription plan's five-hour window (5 is 5 %) on a provider billed by a plan (the
    /// turn's `planMicros` is then present). **0: no cap**; default 0. A workspace made before
    /// that default keeps its stored value. Otherwise 0.000001 to 10000 ([`COST_CAP_MAX_USD`]),
    /// in either unit.
    pub max_cost_per_turn: f64,
    /// Days an Activity entry is kept, 1 to 3650 ([`ACTIVITY_KEEP_DAYS_RANGE`]); older ones
    /// are removed. Default 30; rows written before it existed load the default.
    #[serde(default = "default_keep_days")]
    pub activity_keep_days: u32,
    /// Most Activity entries kept for the workspace, 1000 to 1000000
    /// ([`ACTIVITY_MAX_ENTRIES_RANGE`]); the oldest go first. Default 10000. Never below the
    /// live window of the topic `workspace/<slug>/activity` (1000), so the pane never shows an
    /// entry the store dropped by count.
    #[serde(default = "default_max_entries")]
    pub activity_max_entries: u32,
    /// Minutes a plugin's process may stay idle before it is stopped, 0 to 1440
    /// ([`PLUGIN_IDLE_MINUTES_RANGE`]); **0 means never**. Default 10. A plugin whose manifest
    /// says `backend.keepAlive: true` is never stopped so. A stopped plugin starts again on its
    /// next call. Rows written before it existed load the default.
    #[serde(default = "default_plugin_idle_minutes")]
    pub plugin_idle_minutes: u32,
    /// The most bytes a lesson may grow `.papote/instructions.md` or a workspace agent file
    /// to, 1024 to 65536 ([`INSTRUCTIONS_MAX_BYTES_RANGE`]); default 8192. These files are read
    /// at every step, so the teacher condenses rather than adds past it. A file the person
    /// made larger by hand is still read whole. Rows written before it existed load the default.
    #[serde(default = "default_instructions_max_bytes")]
    pub instructions_max_bytes: u32,
    /// The most bytes one page of `papote.read_conversation` holds, everything included (the
    /// header, the messages, the cards and the closing line), 4096 to 40000
    /// ([`READ_PAGE_MAX_BYTES_RANGE`]); default 30000. A provider refuses a tool result over
    /// about 25k tokens, and text dense in ids and JSON runs about 2.5 characters a token, so
    /// the default leaves room. A longer conversation is read in several pages. Rows written
    /// before it existed load the default.
    #[serde(default = "default_read_page_max_bytes")]
    pub read_page_max_bytes: u32,
    /// "Own working folder by default": whether a new conversation gets its own working folder
    /// (made by the plugin filling `conversation.workingFolder`) when `conversation.create` does
    /// not say. Default `false`: a filler such as Git is opt-in per workspace, since each folder
    /// it makes leaves a branch behind. Only meaningful when the workspace has a filler. Rows
    /// written before it existed load the default.
    #[serde(default = "default_own_working_folder")]
    pub own_working_folder_by_default: bool,
    /// Seconds a `papote.run_trimmed` run may take when the call gives no timeout, 5 to 3600
    /// ([`crate::command::settings::COMMAND_TIMEOUT_SECONDS_RANGE`]); default 120.
    #[serde(default = "crate::command::settings::default_timeout_seconds")]
    pub command_timeout_seconds: u32,
    /// KiB kept of each of a run's output streams, 64 to 65536; default 4096. What a run prints
    /// past it is dropped, and the saved text says how much.
    #[serde(default = "crate::command::settings::default_max_output_kib")]
    pub command_max_output_kib: u32,
    /// Lines of a command result past which it is cut to head and tail, 20 to 2000; default 200.
    #[serde(default = "crate::command::settings::default_result_lines")]
    pub command_result_lines: u32,
    /// Characters of a command result past which it is cut likewise, 2000 to 200000; default
    /// 30000.
    #[serde(default = "crate::command::settings::default_result_chars")]
    pub command_result_chars: u32,
    /// Lines kept from the head of a cut result, 1 to 1000 and below `command_result_lines`;
    /// default 60.
    #[serde(default = "crate::command::settings::default_head_lines")]
    pub command_head_lines: u32,
    /// Most lines one `papote.read_output` returns, 20 to 5000; default 400.
    #[serde(default = "crate::command::settings::default_read_lines")]
    pub command_read_lines: u32,
    /// Error lines `papote.trim_log` shows when the call gives no `maxLines`, 10 to 1000;
    /// default 100.
    #[serde(default = "crate::command::settings::default_trim_lines")]
    pub command_trim_lines: u32,
    /// Days a saved command output is kept, 1 to 3650; default 30. Older ones are removed by
    /// retention (the row stays, so output ids are never reused, and says it was removed).
    #[serde(default = "crate::command::settings::default_outputs_keep_days")]
    pub command_outputs_keep_days: u32,
    /// MiB of saved command output kept for the workspace, 10 to 102400; default 200. The
    /// oldest outputs go first.
    #[serde(default = "crate::command::settings::default_outputs_max_mib")]
    pub command_outputs_max_mib: u32,
    /// Seconds Claude Code may take to start (no `init`), 5 to 600
    /// ([`crate::claude_limits::CLAUDE_START_SECONDS_RANGE`]); default 60.
    #[serde(default = "crate::claude_limits::default_start_seconds")]
    pub claude_start_seconds: u32,
    /// Minutes a Claude Code process may print nothing while no Papote call runs, 1 to 240; default 10.
    #[serde(default = "crate::claude_limits::default_idle_minutes")]
    pub claude_idle_minutes: u32,
    /// Conversations with a Claude Code process at once: 0, no limit (the default), or a
    /// limit of 1 to 16, past which a start waits for a slot
    /// ([`crate::claude_limits::CLAUDE_MAX_PROCESSES_RANGE`]). Rows written before it existed
    /// load the default.
    #[serde(default = "crate::claude_limits::default_max_processes")]
    pub claude_max_processes: u32,
    /// MB (MiB) the process tree of one Claude Code segment (`claude` and what it starts) may
    /// hold, 512 to 32768 ([`crate::claude_limits::CLAUDE_MAX_MEMORY_MB_RANGE`]); default 4096.
    /// Past it the tree is killed and the turn fails.
    #[serde(default = "crate::claude_limits::default_max_memory_mb")]
    pub claude_max_memory_mb: u32,
    /// Minutes a `papote.send_message` call with `wait` waits for the other conversation's
    /// answer when the call gives no `timeoutMinutes`, 1 to 240
    /// ([`crate::send_message_wait::MESSAGE_WAIT_MINUTES_RANGE`]); default 10. Rows written
    /// before it existed load the default.
    #[serde(default = "crate::send_message_wait::default_wait_minutes")]
    pub message_wait_minutes: u32,
}

fn default_own_working_folder() -> bool {
    false
}

/// Allowed values of [`WorkspaceSettings::instructions_max_bytes`].
pub const INSTRUCTIONS_MAX_BYTES_RANGE: std::ops::RangeInclusive<u32> = 1_024..=65_536;

/// Allowed values of [`WorkspaceSettings::read_page_max_bytes`]; 40,000 bytes (about 20k
/// tokens) is the most the provider tolerates.
pub const READ_PAGE_MAX_BYTES_RANGE: std::ops::RangeInclusive<u32> = 4_096..=40_000;

fn default_read_page_max_bytes() -> u32 {
    30_000
}

fn default_instructions_max_bytes() -> u32 {
    8_192
}

impl WorkspaceSettings {
    /// How long a plugin process may stay idle in this workspace before it is stopped;
    /// `None`: never ([`WorkspaceSettings::plugin_idle_minutes`] is 0).
    pub fn plugin_idle_stop(&self) -> Option<std::time::Duration> {
        (self.plugin_idle_minutes > 0)
            .then(|| std::time::Duration::from_secs(u64::from(self.plugin_idle_minutes) * 60))
    }
}

/// Allowed values of [`WorkspaceSettings::plugin_idle_minutes`]: never (0) to a day.
pub const PLUGIN_IDLE_MINUTES_RANGE: std::ops::RangeInclusive<u32> = 0..=1_440;

fn default_plugin_idle_minutes() -> u32 {
    10
}

/// Allowed values of [`WorkspaceSettings::activity_keep_days`]: a day to ten years.
pub const ACTIVITY_KEEP_DAYS_RANGE: std::ops::RangeInclusive<u32> = 1..=3_650;

/// Allowed values of [`WorkspaceSettings::activity_max_entries`]: the topic's live window
/// ([`crate::plugin::activity_log::ACTIVITY_CAPACITY`]) to a million.
pub const ACTIVITY_MAX_ENTRIES_RANGE: std::ops::RangeInclusive<u32> = 1_000..=1_000_000;

/// Why a [`WorkspaceSettings::max_cost_per_turn`] was refused: the field and its bounds.
pub const COST_CAP_INVALID: &str =
    "maxCostPerTurn must be 0 (no cap) or from 0.000001 to 10000 USD";

/// The most one turn may be capped at, in US dollars ($10,000). The shell's Limits page uses
/// the same number.
pub const COST_CAP_MAX_USD: f64 = 10_000.0;

/// Whether `usd` is a valid [`WorkspaceSettings::max_cost_per_turn`]: 0 (no cap) or a finite
/// amount from a millionth of a dollar (so a tiny amount never rounds to "no cap") to
/// [`COST_CAP_MAX_USD`]. The upper bound is checked on the amount as given, before any
/// rounding to micros.
pub fn is_valid_cost_cap(usd: f64) -> bool {
    usd == 0.0 || (usd.is_finite() && usd <= COST_CAP_MAX_USD && super::usd_to_micros(usd) > 0)
}

fn default_keep_days() -> u32 {
    30
}

fn default_max_entries() -> u32 {
    10_000
}

impl Default for WorkspaceSettings {
    fn default() -> Self {
        Self {
            max_steps_per_turn: 0,
            max_cost_per_turn: 0.0,
            activity_keep_days: default_keep_days(),
            activity_max_entries: default_max_entries(),
            plugin_idle_minutes: default_plugin_idle_minutes(),
            instructions_max_bytes: default_instructions_max_bytes(),
            read_page_max_bytes: default_read_page_max_bytes(),
            own_working_folder_by_default: default_own_working_folder(),
            command_timeout_seconds: command::default_timeout_seconds(),
            command_max_output_kib: command::default_max_output_kib(),
            command_result_lines: command::default_result_lines(),
            command_result_chars: command::default_result_chars(),
            command_head_lines: command::default_head_lines(),
            command_read_lines: command::default_read_lines(),
            command_trim_lines: command::default_trim_lines(),
            command_outputs_keep_days: command::default_outputs_keep_days(),
            command_outputs_max_mib: command::default_outputs_max_mib(),
            claude_start_seconds: crate::claude_limits::default_start_seconds(),
            claude_idle_minutes: crate::claude_limits::default_idle_minutes(),
            claude_max_processes: crate::claude_limits::default_max_processes(),
            claude_max_memory_mb: crate::claude_limits::default_max_memory_mb(),
            message_wait_minutes: crate::send_message_wait::default_wait_minutes(),
        }
    }
}

/// A partial change of [`WorkspaceSettings`]: absent fields keep their value.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
#[ts(export)]
pub struct SettingsPatch {
    /// New max steps per turn; 0: no cap.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_steps_per_turn: Option<u32>,
    /// New max cost per turn; 0: no cap, otherwise 0.000001 to 10000 ([`COST_CAP_MAX_USD`]).
    /// US dollars, or percent of the plan's five-hour window on a subscription provider
    /// ([`WorkspaceSettings::max_cost_per_turn`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub max_cost_per_turn: Option<f64>,
    /// New days an Activity entry is kept, 1 to 3650 ([`ACTIVITY_KEEP_DAYS_RANGE`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub activity_keep_days: Option<u32>,
    /// New most Activity entries kept, 1000 to 1000000 ([`ACTIVITY_MAX_ENTRIES_RANGE`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub activity_max_entries: Option<u32>,
    /// New idle minutes before a plugin process is stopped, 0 (never) to 1440
    /// ([`PLUGIN_IDLE_MINUTES_RANGE`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub plugin_idle_minutes: Option<u32>,
    /// New cap on the instructions and workspace agent files a lesson writes, in bytes
    /// ([`INSTRUCTIONS_MAX_BYTES_RANGE`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub instructions_max_bytes: Option<u32>,
    /// New most bytes one page of `papote.read_conversation` holds
    /// ([`READ_PAGE_MAX_BYTES_RANGE`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub read_page_max_bytes: Option<u32>,
    /// New "Own working folder by default" ([`WorkspaceSettings::own_working_folder_by_default`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub own_working_folder_by_default: Option<bool>,
    /// New [`WorkspaceSettings::command_timeout_seconds`] (5 to 3600).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_timeout_seconds: Option<u32>,
    /// New [`WorkspaceSettings::command_max_output_kib`] (64 to 65536).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_max_output_kib: Option<u32>,
    /// New [`WorkspaceSettings::command_result_lines`] (20 to 2000).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_result_lines: Option<u32>,
    /// New [`WorkspaceSettings::command_result_chars`] (2000 to 200000).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_result_chars: Option<u32>,
    /// New [`WorkspaceSettings::command_head_lines`] (1 to 1000, below the result lines).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_head_lines: Option<u32>,
    /// New [`WorkspaceSettings::command_read_lines`] (20 to 5000).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_read_lines: Option<u32>,
    /// New [`WorkspaceSettings::command_trim_lines`] (10 to 1000).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_trim_lines: Option<u32>,
    /// New [`WorkspaceSettings::command_outputs_keep_days`] (1 to 3650).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_outputs_keep_days: Option<u32>,
    /// New [`WorkspaceSettings::command_outputs_max_mib`] (10 to 102400).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub command_outputs_max_mib: Option<u32>,
    /// New [`WorkspaceSettings::claude_start_seconds`] (5 to 600).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claude_start_seconds: Option<u32>,
    /// New [`WorkspaceSettings::claude_idle_minutes`] (1 to 240).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claude_idle_minutes: Option<u32>,
    /// New [`WorkspaceSettings::claude_max_processes`] (0, no limit, or 1 to 16).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claude_max_processes: Option<u32>,
    /// New [`WorkspaceSettings::claude_max_memory_mb`] (512 to 32768).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub claude_max_memory_mb: Option<u32>,
    /// New [`WorkspaceSettings::message_wait_minutes`] (1 to 240).
    #[serde(skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub message_wait_minutes: Option<u32>,
    /// The workspace's folder ([`Workspace::folder`]): absent keeps it, `null` clears it, a
    /// path sets it. The server checks that a path is absolute and an existing folder before
    /// the engine sees it (the core does no IO).
    #[serde(skip_serializing_if = "Option::is_none", with = "crate::present")]
    #[ts(optional, as = "Option<Option<String>>")]
    pub folder: Option<Option<String>>,
    /// The workspace's avatar ([`Workspace::avatar`]): absent keeps it, `null` goes back to
    /// the face derived from the slug, an avatar sets it once
    /// [`WorkspaceAvatar::validate`] accepts it.
    #[serde(skip_serializing_if = "Option::is_none", with = "crate::present")]
    #[ts(optional, as = "Option<Option<WorkspaceAvatar>>")]
    pub avatar: Option<Option<WorkspaceAvatar>>,
}
