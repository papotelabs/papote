// The permission items' wire (wiki: Permissions and approval levels › 8): approval levels
// (`settings.levels`…), the Risk sizes table (`settings.riskSizes`…) and the lists a plugin or
// Papote holds (`plugin.permissions`, `plugin.changePermissions`, `settings.corePermissions`).
// Every shape is a generated binding; only the methods' params and results, which the server
// writes as `json!` objects, are put together here. A level read from the server is a
// `LevelEntry` (its `builtIn` and `locked` rows with it); one sent is an `ApprovalLevel`.

import type { ApprovalLevel } from "@bindings/ApprovalLevel";
import type { LevelEntry } from "@bindings/LevelEntry";
import type { LevelOverride } from "@bindings/LevelOverride";
import type { LevelUses } from "@bindings/LevelUses";
import type { LevelView } from "@bindings/LevelView";
import type { PermissionsView } from "@bindings/PermissionsView";
import type { PluginChangePermissionsParams } from "@bindings/PluginChangePermissionsParams";
import type { PluginChangePermissionsResult } from "@bindings/PluginChangePermissionsResult";
import type { PluginPermissionsParams } from "@bindings/PluginPermissionsParams";
import type { RiskSizesView } from "@bindings/RiskSizesView";
import type { SettingsCoreGrantParams } from "@bindings/SettingsCoreGrantParams";
import type { SettingsLevelIdParams } from "@bindings/SettingsLevelIdParams";
import type { SettingsLevelParams } from "@bindings/SettingsLevelParams";
import type { SettingsLevelResult } from "@bindings/SettingsLevelResult";
import type { SettingsLevelsResult } from "@bindings/SettingsLevelsResult";
import type { SettingsNewLevelParams } from "@bindings/SettingsNewLevelParams";
import type { SettingsRevertLevelOverrideParams } from "@bindings/SettingsRevertLevelOverrideParams";
import type { SettingsRevertLevelOverrideResult } from "@bindings/SettingsRevertLevelOverrideResult";
import type { SettingsSaveLevelOverrideParams } from "@bindings/SettingsSaveLevelOverrideParams";
import type { SettingsSaveLevelOverrideResult } from "@bindings/SettingsSaveLevelOverrideResult";
import type { SettingsSaveLevelParams } from "@bindings/SettingsSaveLevelParams";
import type { SettingsSaveRiskSizesParams } from "@bindings/SettingsSaveRiskSizesParams";
import type { SettingsTryLevelParams } from "@bindings/SettingsTryLevelParams";
import type { SizeRow } from "@bindings/SizeRow";
import type { Verdict } from "@bindings/Verdict";

export type { ApprovalLevel, LevelEntry, LevelOverride, LevelUses, LevelView, RiskSizesView, SizeRow, Verdict };
export type { DeclaredSize } from "@bindings/DeclaredSize";
export type { LevelRule } from "@bindings/LevelRule";
export type { LevelState } from "@bindings/LevelState";
export type { Matched } from "@bindings/Matched";
export type { NeverUsed } from "@bindings/NeverUsed";
export type { SizeCondition } from "@bindings/SizeCondition";
export type { StateOverride } from "@bindings/StateOverride";

/** The level a save sends: the fields of `ApprovalLevel`, without what the server adds to a read one. */
export function levelToSave(level: ApprovalLevel): ApprovalLevel {
  return { id: level.id, name: level.name, description: level.description, rules: level.rules, everythingElse: level.everythingElse };
}

/** The levels', sizes' and lists' methods, merged into `Methods`. */
export interface LevelMethods {
  "settings.levels": { params: Record<string, never>; result: SettingsLevelsResult };
  "settings.level": { params: SettingsLevelParams; result: LevelView };
  "settings.saveLevel": { params: SettingsSaveLevelParams; result: SettingsLevelResult };
  "settings.newLevel": { params: SettingsNewLevelParams; result: SettingsLevelResult };
  /** A built-in level back to Papote's rows. */
  "settings.resetLevel": { params: SettingsLevelIdParams; result: SettingsLevelResult };
  "settings.levelUses": { params: SettingsLevelIdParams; result: LevelUses };
  /** The conversations and defaults that named it move to *Only most important*. */
  "settings.deleteLevel": { params: SettingsLevelIdParams; result: LevelUses };
  "settings.saveLevelOverride": { params: SettingsSaveLevelOverrideParams; result: SettingsSaveLevelOverrideResult };
  "settings.revertLevelOverride": { params: SettingsRevertLevelOverrideParams; result: SettingsRevertLevelOverrideResult };
  /** **Try it**: the row that answers an act (`program:bash`, a value). */
  "settings.tryLevel": { params: SettingsTryLevelParams; result: Verdict };
  "settings.riskSizes": { params: Record<string, never>; result: RiskSizesView };
  /** The whole table. `-32602` for a row of a `tool`, a repeated item or too many rows. */
  "settings.saveRiskSizes": { params: SettingsSaveRiskSizesParams; result: RiskSizesView };
  "settings.resetRiskSizes": { params: Record<string, never>; result: RiskSizesView };
  /** A plugin's Granted and Blocked lists, "What it may touch". */
  "plugin.permissions": { params: PluginPermissionsParams; result: PermissionsView };
  /** **Remove**, **Block** and **Unblock**, all or none: `-32602` for an item not where it should be. */
  "plugin.changePermissions": { params: PluginChangePermissionsParams; result: PluginChangePermissionsResult };
  /** Papote's own Granted and Blocked lists in a workspace (changed with `settings.changeCoreGrant`). */
  "settings.corePermissions": { params: SettingsCoreGrantParams; result: PermissionsView };
}

export type { ItemsChange } from "@bindings/ItemsChange";
export type { PermissionsView };
