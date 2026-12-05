//! [`SettingsPatch`] as read from the wire.

use super::SettingsPatch;
use crate::workspace_avatar::WorkspaceAvatar;
use serde::Deserialize;

/// `SettingsPatch`'s `Deserialize` goes through it because `folder` needs a custom field
/// deserializer, which ts-rs cannot parse on a type it exports (it warned on every build); this
/// one is not exported.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct PatchWire {
    #[serde(default)]
    max_steps_per_turn: Option<u32>,
    #[serde(default)]
    max_cost_per_turn: Option<f64>,
    #[serde(default)]
    activity_keep_days: Option<u32>,
    #[serde(default)]
    activity_max_entries: Option<u32>,
    #[serde(default)]
    plugin_idle_minutes: Option<u32>,
    #[serde(default)]
    instructions_max_bytes: Option<u32>,
    #[serde(default)]
    read_page_max_bytes: Option<u32>,
    #[serde(default)]
    own_working_folder_by_default: Option<bool>,
    #[serde(default)]
    command_timeout_seconds: Option<u32>,
    #[serde(default)]
    command_max_output_kib: Option<u32>,
    #[serde(default)]
    command_result_lines: Option<u32>,
    #[serde(default)]
    command_result_chars: Option<u32>,
    #[serde(default)]
    command_head_lines: Option<u32>,
    #[serde(default)]
    command_read_lines: Option<u32>,
    #[serde(default)]
    command_trim_lines: Option<u32>,
    #[serde(default)]
    command_outputs_keep_days: Option<u32>,
    #[serde(default)]
    command_outputs_max_mib: Option<u32>,
    #[serde(default)]
    claude_start_seconds: Option<u32>,
    #[serde(default)]
    claude_idle_minutes: Option<u32>,
    #[serde(default)]
    claude_max_processes: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    folder: Option<Option<String>>,
    #[serde(default, deserialize_with = "present")]
    avatar: Option<Option<WorkspaceAvatar>>,
}

impl<'de> Deserialize<'de> for SettingsPatch {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let PatchWire {
            max_steps_per_turn,
            max_cost_per_turn,
            activity_keep_days,
            activity_max_entries,
            plugin_idle_minutes,
            instructions_max_bytes,
            read_page_max_bytes,
            own_working_folder_by_default,
            command_timeout_seconds,
            command_max_output_kib,
            command_result_lines,
            command_result_chars,
            command_head_lines,
            command_read_lines,
            command_trim_lines,
            command_outputs_keep_days,
            command_outputs_max_mib,
            claude_start_seconds,
            claude_idle_minutes,
            claude_max_processes,
            folder,
            avatar,
        } = PatchWire::deserialize(d)?;
        Ok(Self {
            max_steps_per_turn,
            max_cost_per_turn,
            activity_keep_days,
            activity_max_entries,
            plugin_idle_minutes,
            instructions_max_bytes,
            read_page_max_bytes,
            own_working_folder_by_default,
            command_timeout_seconds,
            command_max_output_kib,
            command_result_lines,
            command_result_chars,
            command_head_lines,
            command_read_lines,
            command_trim_lines,
            command_outputs_keep_days,
            command_outputs_max_mib,
            claude_start_seconds,
            claude_idle_minutes,
            claude_max_processes,
            folder,
            avatar,
        })
    }
}

/// A field that is present, `null` included, is `Some`: with `#[serde(default)]` an absent one
/// stays `None`, so a patch tells "clear" from "keep".
fn present<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    T::deserialize(d).map(Some)
}
