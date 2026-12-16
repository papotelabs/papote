//! The approval levels' methods (spec: Approval levels per workspace; Settings › Agents & models ›
//! Approval levels): a workspace's levels and its Always deny list, or the template new
//! workspaces are given, edited, deleted and tried. Thin calls into the engine.
//!
//! Every level method names its `scope`: `{ "workspace": "<slug>" }` or `"template"`
//! ([`LevelScope`]); a workspace that is none is refused as not found.
//!
//! - `settings.levels` `{ scope }`: every level of the scope, Papote's four first.
//! - `settings.level` `{ scope, level }`: one level with the rules that can never match (a
//!   locked row, an Always deny item or a rule above covers them).
//! - `settings.saveLevel` `{ scope, level }`: a built-in level edited, or one of the person's
//!   own, saved whole.
//! - `settings.newLevel` `{ scope, copy, name }`: a level of their own, a copy of `copy`.
//! - `settings.resetLevel` `{ scope, level }`: a built-in level back to Papote's own rows
//!   (never the template's).
//! - `settings.levelUses` / `settings.deleteLevel` `{ scope, level }`: what names a level of the
//!   scope (the workspace's conversations and defaults; for the template, the conversations
//!   outside any workspace), and its deletion, which moves those to *Only most important*.
//! - `settings.tryLevel` `{ scope, level, act }`: the row that answers an act, Always deny
//!   included (`matched: { row: "always-deny", index }`).
//! - `settings.alwaysDeny` `{ scope }` / `settings.saveAlwaysDeny` `{ scope, items }`: the
//!   scope's Always deny list, read or saved whole (each item once).
//! - `settings.riskSizes` `{ }`: the Risk sizes table as the person has it (`rows`), Papote's
//!   (`shipped`) and what plugins declare for their tools (`declared`). The same everywhere.
//! - `settings.saveRiskSizes` `{ rows }` / `settings.resetRiskSizes` `{ }`: the whole table
//!   saved, or Papote's rows again.

use crate::methods::App;
use crate::rpc::{RpcError, parse_params, to_json};
use papote_core::approval_levels::LevelScope;
use papote_core::choice::ApprovalMode;
use papote_core::engine::LevelEntry;
use papote_core::permission_items::{ApprovalLevel, Item, SizeRow};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use ts_rs::TS;

/// `settings.riskSizes` and `settings.resetRiskSizes` params: none.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsNoParams {}

/// `settings.levels` and `settings.alwaysDeny` params: whose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsScopeParams {
    /// A workspace's levels, or the template's.
    pub scope: LevelScope,
}

/// `settings.level`, `settings.resetLevel`, `settings.levelUses` and `settings.deleteLevel`
/// params: one level of a scope.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsLevelParams {
    /// A workspace's levels, or the template's.
    pub scope: LevelScope,
    /// The level's id.
    pub level: ApprovalMode,
}

/// `settings.saveLevel` params: the level, saved whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsSaveLevelParams {
    /// A workspace's levels, or the template's.
    pub scope: LevelScope,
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
    /// A workspace's levels, or the template's: where the copy is made.
    pub scope: LevelScope,
    /// The level of the scope the new one is a copy of.
    pub copy: ApprovalMode,
    /// Its name.
    pub name: String,
}

/// `settings.tryLevel` params (**Try it**).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsTryLevelParams {
    /// A workspace's levels, or the template's: its Always deny list answers too.
    pub scope: LevelScope,
    /// The level's id.
    pub level: ApprovalMode,
    /// The act to answer: `program:bash`, a value.
    pub act: String,
}

/// `settings.saveAlwaysDeny` params: the whole list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(deny_unknown_fields)]
#[ts(export)]
pub struct SettingsSaveAlwaysDenyParams {
    /// A workspace's list, or the template's.
    pub scope: LevelScope,
    /// The items (`program:docker`, `network:https://*.example.com`), in order; one that is
    /// no item is `-32602`, more than 200 too.
    #[ts(as = "Vec<String>")]
    pub items: Vec<Item>,
}

/// `settings.levels` result: every level of the scope, Papote's four first.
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

/// `settings.alwaysDeny` and `settings.saveAlwaysDeny` result: the list as kept.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[ts(export)]
pub struct SettingsAlwaysDenyResult {
    /// The items, in order; `matched.index` of an `always-deny` row points here.
    #[ts(as = "Vec<String>")]
    pub items: Vec<Item>,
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
            "settings.tryLevel" => self.level_try(params).await,
            "settings.alwaysDeny" => self.always_deny(params).await,
            "settings.saveAlwaysDeny" => self.always_deny_save(params).await,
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
        let p: SettingsScopeParams = parse_params(params)?;
        let levels = self.engine.levels(&p.scope).await?;
        to_json(SettingsLevelsResult { levels })
    }

    async fn level_view(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelParams = parse_params(params)?;
        to_json(self.engine.level_in(&p.scope, &p.level).await?)
    }

    async fn level_save(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSaveLevelParams = parse_params(params)?;
        let level = self.engine.save_level(&p.scope, p.level).await?;
        to_json(SettingsLevelResult { level })
    }

    async fn level_new(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsNewLevelParams = parse_params(params)?;
        let level = self.engine.new_level(&p.scope, &p.copy, &p.name).await?;
        to_json(SettingsLevelResult { level })
    }

    async fn level_reset(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelParams = parse_params(params)?;
        let level = self.engine.reset_level(&p.scope, &p.level).await?;
        to_json(SettingsLevelResult { level })
    }

    async fn level_uses(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelParams = parse_params(params)?;
        to_json(self.engine.level_uses(&p.scope, &p.level).await?)
    }

    async fn level_delete(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsLevelParams = parse_params(params)?;
        to_json(self.engine.delete_level(&p.scope, &p.level).await?)
    }

    async fn level_try(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsTryLevelParams = parse_params(params)?;
        to_json(self.engine.try_level(&p.scope, &p.level, &p.act).await?)
    }

    async fn always_deny(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsScopeParams = parse_params(params)?;
        let items = self.engine.always_deny(&p.scope).await?;
        to_json(SettingsAlwaysDenyResult { items })
    }

    async fn always_deny_save(&self, params: Value) -> Result<Value, RpcError> {
        let p: SettingsSaveAlwaysDenyParams = parse_params(params)?;
        let items = self.engine.save_always_deny(&p.scope, p.items).await?;
        to_json(SettingsAlwaysDenyResult { items })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_field_a_method_does_not_read_is_refused_and_the_scope_is_named() {
        let old =
            parse_params::<SettingsLevelParams>(json!({ "level": "mine", "workspace": "dev" }));
        assert!(old.is_err(), "the old `workspace` field is not read");
        let none = parse_params::<SettingsLevelParams>(json!({ "level": "mine" }));
        assert!(none.is_err(), "a scope is always named");
        let here = json!({ "scope": { "workspace": "dev" }, "level": "mine" });
        assert!(parse_params::<SettingsLevelParams>(here).is_ok());
        let template = json!({ "scope": "template" });
        assert!(parse_params::<SettingsScopeParams>(template).is_ok());
        let bad = json!({ "scope": "template", "items": ["nope"] });
        assert!(parse_params::<SettingsSaveAlwaysDenyParams>(bad).is_err());
        assert!(parse_params::<SettingsNoParams>(json!({ "all": true })).is_err());
        assert!(parse_params::<SettingsNoParams>(Value::Null).is_ok());
    }
}
