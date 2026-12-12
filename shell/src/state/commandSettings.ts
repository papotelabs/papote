// Settings › This workspace › Commands: the limits of the command tool (`papote.run_trimmed`,
// `papote.read_output`, `papote.trim_log`) and the retention of saved outputs, read as typed and
// checked as `settings.set` will. The ranges and defaults are the server's
// (crates/papote-core/src/command/settings.rs), which refuses anything outside them. Pure: the view
// and the tests share it.

import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { wholeFields, type FieldCheck, type FieldDrafts, type FieldErrors, type WholeField } from "./fieldLimits";
import { sendChecked, type SaveOutcome, type SettingsRequest } from "./settingsForm";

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

export interface CommandField extends WholeField<CommandKey> {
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

const fields = wholeFields(COMMAND_FIELDS, "command");

/** The field of `key`. */
export const commandField = fields.field;
/** Whether a field's draft is its default (the Reset button is then disabled). */
export const isDefault = fields.isDefault;

export type CommandDrafts = FieldDrafts<CommandKey>;
export type CommandErrors = FieldErrors<CommandKey>;
export type CommandCheck = FieldCheck<CommandKey>;

/**
 * Checks the fields in `keys`; the patch holds only those that differ from what is saved. The
 * head must stay below the result lines, as the server requires.
 */
export function checkCommands(keys: readonly CommandKey[], drafts: CommandDrafts, saved: WorkspaceSettings): CommandCheck {
  const { values, errors } = fields.parse(keys, drafts);
  checkHeadBelowLines(values, saved, errors);
  if (Object.keys(errors).length > 0) return { ok: false, errors };
  return { ok: true, patch: fields.patchOf(values, saved) };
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
