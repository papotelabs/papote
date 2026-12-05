// Settings › This workspace › Commands: the limits of the command tool (`papote.run_trimmed`,
// `papote.read_output`, `papote.trim_log`) and the retention of saved outputs, read as typed and
// checked as `settings.set` will. The ranges and defaults are the server's
// (crates/papote-core/src/command/settings.rs), which refuses anything outside them. Pure: the view
// and the tests share it.

import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import type { SettingsPatch } from "@bindings/SettingsPatch";
import { parseWholeInRange, sendChecked, type SaveOutcome, type SettingsRequest } from "./settingsForm";

/** The settings fields this section edits. */
export type CommandKey =
  | "commandTimeoutSeconds"
  | "commandMaxOutputKib"
  | "commandResultLines"
  | "commandResultChars"
  | "commandHeadLines"
  | "commandReadLines"
  | "commandTrimLines"
  | "commandOutputsKeepDays"
  | "commandOutputsMaxMib";

export interface CommandField {
  key: CommandKey;
  min: number;
  max: number;
  default: number;
  /** Singular and plural of what the field counts, for messages and the unit beside the field. */
  unit: { one: string; many: string };
  /** Shown in the page's main card, or in the collapsed Advanced group. */
  group: "main" | "advanced";
}

/** The fields in the order the page shows them. */
export const COMMAND_FIELDS: readonly CommandField[] = [
  { key: "commandTimeoutSeconds", min: 5, max: 3600, default: 120, unit: { one: "second", many: "seconds" }, group: "main" },
  { key: "commandOutputsKeepDays", min: 1, max: 3650, default: 30, unit: { one: "day", many: "days" }, group: "main" },
  { key: "commandOutputsMaxMib", min: 10, max: 102_400, default: 200, unit: { one: "MiB", many: "MiB" }, group: "main" },
  { key: "commandMaxOutputKib", min: 64, max: 65_536, default: 4096, unit: { one: "KiB", many: "KiB" }, group: "advanced" },
  { key: "commandResultLines", min: 20, max: 2000, default: 200, unit: { one: "line", many: "lines" }, group: "advanced" },
  { key: "commandResultChars", min: 2000, max: 200_000, default: 30_000, unit: { one: "character", many: "characters" }, group: "advanced" },
  { key: "commandHeadLines", min: 1, max: 1000, default: 60, unit: { one: "line", many: "lines" }, group: "advanced" },
  { key: "commandReadLines", min: 20, max: 5000, default: 400, unit: { one: "line", many: "lines" }, group: "advanced" },
  { key: "commandTrimLines", min: 10, max: 1000, default: 100, unit: { one: "line", many: "lines" }, group: "advanced" },
];

/** The field of `key`. */
export function commandField(key: CommandKey): CommandField {
  const field = COMMAND_FIELDS.find((f) => f.key === key);
  if (!field) throw new Error(`Unknown command setting: ${key}`);
  return field;
}

/** What the person typed per field, or absent/null while the field shows the saved value. */
export type CommandDrafts = Partial<Record<CommandKey, string | null>>;
export type CommandErrors = Partial<Record<CommandKey, string>>;

export type CommandCheck =
  | { ok: true; patch: SettingsPatch }
  | { ok: false; errors: CommandErrors };

/** Whether a field's draft differs from its default (for the Reset button). */
export function isDefault(field: CommandField, text: string): boolean {
  return text.trim() === String(field.default);
}

/**
 * Checks the fields in `keys`; the patch holds only those that differ from what is saved. The
 * head must stay below the result lines, as the server requires.
 */
export function checkCommands(keys: readonly CommandKey[], drafts: CommandDrafts, saved: WorkspaceSettings): CommandCheck {
  const errors: CommandErrors = {};
  const patch: SettingsPatch = {};
  const values: Partial<Record<CommandKey, number>> = {};
  for (const key of keys) {
    const draft = drafts[key];
    if (draft === null || draft === undefined) continue;
    const field = commandField(key);
    const parsed = parseWholeInRange(draft, field, field.unit);
    if (!parsed.ok) errors[key] = parsed.error;
    else values[key] = parsed.value;
  }
  checkHeadBelowLines(values, saved, errors);
  if (Object.keys(errors).length > 0) return { ok: false, errors };
  for (const key of keys) {
    const value = values[key];
    if (value !== undefined && value !== saved[key]) patch[key] = value;
  }
  return { ok: true, patch };
}

/** Adds the "head below the result lines" error to the field that was changed, unless it already has one. */
function checkHeadBelowLines(values: Partial<Record<CommandKey, number>>, saved: WorkspaceSettings, errors: CommandErrors): void {
  const head = values.commandHeadLines ?? saved.commandHeadLines;
  const lines = values.commandResultLines ?? saved.commandResultLines;
  if (head < lines) return;
  const msg = `The head (${head}) must be below the result lines (${lines}), so a tail is left.`;
  if (values.commandHeadLines !== undefined && !errors.commandHeadLines) errors.commandHeadLines = msg;
  else if (values.commandResultLines !== undefined && !errors.commandResultLines) errors.commandResultLines = msg;
}

/** As `saveCaps`, for the command fields in `keys`: one `settings.set`, only if something changed. */
export function saveCommands(
  workspace: string,
  keys: readonly CommandKey[],
  drafts: CommandDrafts,
  saved: WorkspaceSettings,
  request: SettingsRequest,
): Promise<SaveOutcome<CommandErrors>> {
  return sendChecked(workspace, checkCommands(keys, drafts, saved), request);
}
