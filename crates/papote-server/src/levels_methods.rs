//! The approval levels' methods (wiki: Permissions and approval levels › 8, Settings › Agents ›
//! Approval levels): the levels the person has, edits and deletes, what a workspace changes in
//! one, and **Try it**. Thin calls into the engine.
//!
//! - `settings.levels` `{ }`: every level, Papote's four first, as the person has them.
//! - `settings.level` `{ level, workspace? }`: one level as a workspace sees it (its changes
//!   applied) with the rules that can never match.
//! - `settings.saveLevel` `{ level }`: a built-in level edited, or one of their own, saved whole.
//! - `settings.newLevel` `{ copy, name }`: a level of their own, a copy of `copy`.
//! - `settings.resetLevel` `{ level }`: a built-in level back to Papote's rows.
//! - `settings.levelUses` / `settings.deleteLevel` `{ level }`: what names a level, and its
//!   deletion, which moves those to *Only most important*. A `workspace` is refused here, as
//!   by `settings.resetLevel`: they act on the person's level, which no workspace changes.
//! - `settings.saveLevelOverride` `{ workspace, change }` / `settings.revertLevelOverride`
//!   `{ workspace, level }`: what a workspace adds to a level and changes in it.
//! - `settings.tryLevel` `{ level, act, workspace? }`: the row that answers an act.
//! - `settings.riskSizes` `{ }`: the Risk sizes table as the person has it (`rows`), Papote's
//!   (`shipped`) and what plugins declare for their tools (`declared`).
//! - `settings.saveRiskSizes` `{ rows }` / `settings.resetRiskSizes` `{ }`: the whole table
//!   saved, or Papote's rows again.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::choice::ApprovalMode;
use papote_core::engine::LevelEntry;
use papote_core::ids::WorkspaceSlug;
use papote_core::permission_items::{ApprovalLevel, LevelOverride, SizeRow};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `settings.levels`, `settings.riskSizes` and `settings.resetRiskSizes` params: none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsNoParams {}

/// `settings.level` and `settings.tryLevel`'s level, as a workspace sees it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SettingsLevelParams {
    /// The level's id.
    pub level: ApprovalMode,
    /// The workspace whose changes are applied; absent: the level as the person has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
}

/// `settings.resetLevel`, `settings.levelUses` and `settings.deleteLevel` params: a level
/// of the person's, which no workspace changes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsLevelIdParams {
    /// The level's id.
    pub level: ApprovalMode,
}

/// `settings.saveLevel` params: the level, saved whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsSaveLevelParams {
    /// A built-in level edited, or one of the person's own.
    pub level: ApprovalLevel,
}

/// `settings.saveRiskSizes` params: the whole Risk sizes table.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsSaveRiskSizesParams {
    /// Every row; `-32602` for a row of a `tool`, a repeated item or too many rows.
    pub rows: Vec<SizeRow>,
}

/// `settings.newLevel` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsNewLevelParams {
    /// The level the new one is a copy of.
    pub copy: ApprovalMode,
    /// Its name.
    pub name: String,
}

/// `settings.saveLevelOverride` params: what a workspace adds to a level and changes in it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsSaveLevelOverrideParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// Its change, saved whole.
    pub change: LevelOverride,
}

/// `settings.revertLevelOverride` params.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsRevertLevelOverrideParams {
    /// The workspace.
    pub workspace: WorkspaceSlug,
    /// The level whose change in it is dropped.
    pub level: ApprovalMode,
}

/// `settings.tryLevel` params (**Try it**).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[ts(export)]
pub struct SettingsTryLevelParams {
    /// The level's id.
    pub level: ApprovalMode,
    /// The act to answer: `program:bash`, a value.
    pub act: String,
    /// The workspace whose changes are applied; absent: the level as the person has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[ts(optional)]
    pub workspace: Option<WorkspaceSlug>,
}

/// `settings.levels` result: every level, Papote's four first.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SettingsLevelsResult {
    /// Each with its `builtIn` and `locked` rows.
    pub levels: Vec<LevelEntry>,
}

/// `settings.saveLevel`, `settings.newLevel` and `settings.resetLevel` result: the level
/// as saved.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SettingsLevelResult {
    /// The level, as `settings.levels` lists it.
    pub level: LevelEntry,
}

/// `settings.saveLevelOverride` result: the change as saved.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SettingsSaveLevelOverrideResult {
    /// The workspace's change.
    pub change: LevelOverride,
}

/// `settings.revertLevelOverride` result.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SettingsRevertLevelOverrideResult {
    /// Whether there was a change to drop.
    pub reverted: bool,
}

impl App {
    /// The `settings.*` methods of approval levels; `None` for another method.
    pub(crate) async fn call_levels_method(
        &self,
        method: &str,
        params: Value,
    ) -> Option<Result<Value, RpcError>> {
        Some(match method {
            "settings.levels" => self.levels_list(params).await,
            "settings.level" => self.level_view(params).await,
            "settings.saveLevel" => self.level_save(params).await,
            "settings.newLevel" => self.level_new(params).await,
            "settings.resetLevel" => self.level_reset(params).await,
            "settings.levelUses" => self.level_uses(params).await,
            "settings.deleteLevel" => self.level_delete(params).await,
            "settings.saveLevelOverride" => self.level_override_save(params).await,
            "settings.revertLevelOverride" => self.level_override_revert(params).await,
            "settings.tryLevel" => self.level_try(params).await,
            "settings.riskSizes" => self.risk_sizes(params).await,
            "settings.saveRiskSizes" => self.risk_sizes_save(params).await,
            "settings.resetRiskSizes" => self.risk_sizes_reset(params).await,
            _ => return None,
        })
    }

    async fn risk_sizes(&self, params: Value) -> Result<Value, RpcError> {
        let SettingsNoParams {} = parse_params(params)?;
        to_json(self.engine.risk_sizes_view().await)
    }

    async fn risk_sizes_reset(&self, params: Value) -> Result<Value, RpcError> {
        let SettingsNoParams {} = parse_params(params)?;
        to_json(self.engine.reset_risk_sizes().await?)
    }

    async fn risk_sizes_save(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSaveRiskSizesParams = parse_params(params)?;
        to_json(self.engine.save_risk_sizes(p.rows).await?)
    }

    async fn levels_list(&self, params: Value) -> Result<Value, RpcError> {
        let SettingsNoParams {} = parse_params(params)?;
        let levels = self.engine.levels().await?;
        to_json(SettingsLevelsResult { levels })
    }

    async fn level_view(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelParams = parse_params(params)?;
        to_json(self.engine.level_in(p.workspace.as_ref(), &p.level).await?)
    }

    async fn level_save(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSaveLevelParams = parse_params(params)?;
        let level = self.engine.save_level(p.level).await?;
        to_json(SettingsLevelResult { level })
    }

    async fn level_new(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsNewLevelParams = parse_params(params)?;
        let level = self.engine.new_level(&p.copy, &p.name).await?;
        to_json(SettingsLevelResult { level })
    }

    async fn level_reset(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelIdParams = parse_params(params)?;
        let level = self.engine.reset_level(&p.level).await?;
        to_json(SettingsLevelResult { level })
    }

    async fn level_uses(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelIdParams = parse_params(params)?;
        to_json(self.engine.level_uses(&p.level).await?)
    }

    async fn level_delete(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelIdParams = parse_params(params)?;
        to_json(self.engine.delete_level(&p.level).await?)
    }

    async fn level_override_save(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSaveLevelOverrideParams = parse_params(params)?;
        let change = self
            .engine
            .save_level_override(&p.workspace, p.change)
            .await?;
        to_json(SettingsSaveLevelOverrideResult { change })
    }

    async fn level_override_revert(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsRevertLevelOverrideParams = parse_params(params)?;
        let reverted = self
            .engine
            .delete_level_override(&p.workspace, &p.level)
            .await?;
        to_json(SettingsRevertLevelOverrideResult { reverted })
    }

    async fn level_try(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsTryLevelParams = parse_params(params)?;
        to_json(
            self.engine
                .try_level(p.workspace.as_ref(), &p.level, &p.act)
                .await?,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_field_a_method_does_not_read_is_refused() {
        let level_only =
            parse_params::<SettingsLevelIdParams>(json!({ "level": "mine", "workspace": "dev" }));
        assert!(level_only.is_err(), "workspace was ignored");
        assert!(parse_params::<SettingsNoParams>(json!({ "all": true })).is_err());
        assert!(parse_params::<SettingsNoParams>(Value::Null).is_ok());
    }
}
