//! Settings › This workspace: the per-turn caps, the Activity log's retention, the plugins'
//! idle stop (told to the plugin host at once), the
//! workspace's folder ([`crate::conversation::Workspace::folder`]) and its avatar
//! ([`crate::conversation::Workspace::avatar`]), changed by one partial patch. The new
//! retention applies at the log's next prune (the server prunes a workspace right after its
//! retention changes).

use super::{Engine, EngineError};
use crate::conversation::{
    ACTIVITY_KEEP_DAYS_RANGE, ACTIVITY_MAX_ENTRIES_RANGE, INSTRUCTIONS_MAX_BYTES_RANGE,
    PLUGIN_IDLE_MINUTES_RANGE, READ_PAGE_MAX_BYTES_RANGE, SettingsPatch, Workspace,
    WorkspaceSettings, usd_to_micros,
};
use crate::ids::WorkspaceSlug;
use crate::path;
use crate::store::ChangeSet;
use crate::view::{PatchOp, Topic};
use std::ops::RangeInclusive;
use std::path::PathBuf;

impl Engine {
    /// Changes some settings of a workspace, all or none: a bad field changes nothing.
    ///
    /// A `folder` is taken as given: the caller (the server) has checked that it is an
    /// absolute path to an existing folder, which the core cannot. A folder that changes is
    /// saved, published as `set ["workspace", "folder"]` (and the whole record on
    /// `workspaces`, after every change), and given to the plugin host, which
    /// restarts the workspace's wasm plugins on it
    /// ([`crate::plugin::PluginHost::set_workspace_folder`]). Returns the settings, as before
    /// the folder existed, so an older shell reads the same result.
    ///
    /// An `avatar` is checked here ([`crate::workspace_avatar::WorkspaceAvatar::validate`]:
    /// an image must decode, match its type and fit the cap); one that changes is saved and
    /// published as `set ["workspace", "avatar"]`, and with the whole record on `workspaces`.
    pub async fn set_settings(
        &self,
        slug: &WorkspaceSlug,
        patch: &SettingsPatch,
    ) -> Result<WorkspaceSettings, EngineError> {
        let edit = self.edit_workspace(slug).await;
        let mut ws = self.workspace(slug).await?;
        apply_workspace_fields(&mut ws.settings, patch)?;
        super::settings_command::apply(&mut ws.settings, patch)?;
        super::settings_claude::apply(&mut ws.settings, patch)?;
        let folder_changed = apply_folder(&mut ws, patch)?;
        let avatar_changed = apply_avatar(&mut ws, patch)?;
        self.commit(ChangeSet {
            workspaces: vec![ws.clone()],
            ..Default::default()
        })
        .await?;
        let mut ops = vec![PatchOp::set(path!["workspace", "settings"], &ws.settings)];
        if folder_changed {
            ops.push(PatchOp::set(path!["workspace", "folder"], &ws.folder));
        }
        if avatar_changed {
            ops.push(PatchOp::set(path!["workspace", "avatar"], &ws.avatar));
        }
        self.ports
            .sink
            .publish(&Topic::Workspace(slug.clone()), ops);
        self.publish_in_list(&ws).await?;
        // Let go only once published: a deletion waiting on the hold publishes its `null` after.
        drop(edit);
        if folder_changed {
            self.ports
                .plugins
                .set_workspace_folder(slug, ws.folder.as_ref().map(PathBuf::from));
        }
        if patch.plugin_idle_minutes.is_some() {
            self.ports
                .plugins
                .set_idle_stop(slug, ws.settings.plugin_idle_stop());
        }
        if patch.command_outputs_keep_days.is_some() || patch.command_outputs_max_mib.is_some() {
            // The new retention applies now; the setting is saved even if this fails.
            self.prune_outputs_logged(slug).await;
        }
        Ok(ws.settings)
    }
}

/// A ranged field of a patch: its wire name, its new value, its range, a note on the range's
/// low end, and the field it sets.
pub(super) type Ranged<'a> = (
    &'static str,
    Option<u32>,
    RangeInclusive<u32>,
    &'static str,
    &'a mut u32,
);

/// Applies the caps, the Activity log's retention, the idle stop and the working-folder
/// default of `patch`. A bad field is `Invalid`; the caller then drops `settings`.
fn apply_workspace_fields(
    settings: &mut WorkspaceSettings,
    patch: &SettingsPatch,
) -> Result<(), EngineError> {
    if let Some(steps) = patch.max_steps_per_turn {
        if steps == 0 {
            return Err(EngineError::Invalid(
                "maxStepsPerTurn must be at least 1".into(),
            ));
        }
        settings.max_steps_per_turn = steps;
    }
    if let Some(cost) = patch.max_cost_per_turn {
        if usd_to_micros(cost) == 0 {
            return Err(EngineError::Invalid(
                "maxCostPerTurn must be above 0".into(),
            ));
        }
        settings.max_cost_per_turn = cost;
    }
    let ranged: [Ranged<'_>; 6] = [
        (
            "activityKeepDays",
            patch.activity_keep_days,
            ACTIVITY_KEEP_DAYS_RANGE,
            "",
            &mut settings.activity_keep_days,
        ),
        (
            "activityMaxEntries",
            patch.activity_max_entries,
            ACTIVITY_MAX_ENTRIES_RANGE,
            "",
            &mut settings.activity_max_entries,
        ),
        (
            "pluginIdleMinutes",
            patch.plugin_idle_minutes,
            PLUGIN_IDLE_MINUTES_RANGE,
            " (never)",
            &mut settings.plugin_idle_minutes,
        ),
        (
            "instructionsMaxBytes",
            patch.instructions_max_bytes,
            INSTRUCTIONS_MAX_BYTES_RANGE,
            "",
            &mut settings.instructions_max_bytes,
        ),
        (
            "readPageMaxBytes",
            patch.read_page_max_bytes,
            READ_PAGE_MAX_BYTES_RANGE,
            "",
            &mut settings.read_page_max_bytes,
        ),
        (
            "messageWaitMinutes",
            patch.message_wait_minutes,
            crate::send_message_wait::MESSAGE_WAIT_MINUTES_RANGE,
            "",
            &mut settings.message_wait_minutes,
        ),
    ];
    apply_ranged(ranged)?;
    if let Some(own) = patch.own_working_folder_by_default {
        settings.own_working_folder_by_default = own;
    }
    Ok(())
}

/// Sets each ranged field a patch names, all or none: every value is checked against its range
/// first, and the first one outside it is `Invalid`, with nothing set.
pub(super) fn apply_ranged<'a>(
    fields: impl IntoIterator<Item = Ranged<'a>>,
) -> Result<(), EngineError> {
    let mut named: Vec<(u32, &'a mut u32)> = Vec::new();
    for (name, value, range, low_note, field) in fields {
        let Some(value) = value else { continue };
        if !range.contains(&value) {
            return Err(EngineError::Invalid(format!(
                "{name} must be from {}{low_note} to {}",
                range.start(),
                range.end()
            )));
        }
        named.push((value, field));
    }
    for (value, field) in named {
        *field = value;
    }
    Ok(())
}

/// Applies the patch's `folder`; whether it changed. A blank path is `Invalid`.
fn apply_folder(ws: &mut Workspace, patch: &SettingsPatch) -> Result<bool, EngineError> {
    match &patch.folder {
        Some(Some(f)) if f.trim().is_empty() => Err(EngineError::Invalid(
            "folder must be a path, or null to clear it".into(),
        )),
        Some(folder) if *folder != ws.folder => {
            ws.folder = folder.clone();
            Ok(true)
        }
        _ => Ok(false),
    }
}

/// Applies the patch's `avatar`, checked only when it changes; whether it changed.
fn apply_avatar(ws: &mut Workspace, patch: &SettingsPatch) -> Result<bool, EngineError> {
    let Some(avatar) = patch.avatar.as_ref().filter(|a| **a != ws.avatar) else {
        return Ok(false);
    };
    if let Some(a) = avatar {
        a.validate().map_err(EngineError::Invalid)?;
    }
    ws.avatar = avatar.clone();
    Ok(true)
}
