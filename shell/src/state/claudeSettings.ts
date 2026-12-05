// Settings › This workspace › Claude Code: the provider's three limits, read as typed and checked
// as `settings.set` will. The ranges and defaults are the server's
// (crates/papote-core/src/claude_limits.rs), which refuses anything outside them. Pure: the view
// and the tests share it. Built as commandSettings.ts is.

import type { SettingsPatch } from "@bindings/SettingsPatch";
import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { parseWholeInRange, sendChecked, type SaveOutcome, type SettingsRequest } from "./settingsForm";

/** The settings fields this section edits. */
export type ClaudeKey = "claudeStartSeconds" | "claudeIdleMinutes" | "claudeMaxProcesses";

export interface ClaudeField {
  key: ClaudeKey;
  min: number;
  max: number;
  default: number;
  /** Singular and plural of what the field counts, for messages and the unit beside the field. */
  unit: { one: string; many: string };
}

/** The fields in the order the page shows them. */
export const CLAUDE_FIELDS: readonly ClaudeField[] = [
  { key: "claudeStartSeconds", min: 5, max: 600, default: 60, unit: { one: "second", many: "seconds" } },
  { key: "claudeIdleMinutes", min: 1, max: 240, default: 10, unit: { one: "minute", many: "minutes" } },
  { key: "claudeMaxProcesses", min: 1, max: 16, default: 4, unit: { one: "process", many: "processes" } },
];

/** The field of `key`. */
export function claudeField(key: ClaudeKey): ClaudeField {
  const field = CLAUDE_FIELDS.find((f) => f.key === key);
  if (!field) throw new Error(`Unknown Claude Code setting: ${key}`);
  return field;
}

/** What the person typed per field, or absent/null while the field shows the saved value. */
export type ClaudeDrafts = Partial<Record<ClaudeKey, string | null>>;
export type ClaudeErrors = Partial<Record<ClaudeKey, string>>;

export type ClaudeCheck =
  | { ok: true; patch: SettingsPatch }
  | { ok: false; errors: ClaudeErrors };

/** Whether a field's draft is its default (for the Reset button). */
export function isClaudeDefault(field: ClaudeField, text: string): boolean {
  return text.trim() === String(field.default);
}

/** Checks the fields; the patch holds only those that differ from what is saved. */
export function checkClaude(drafts: ClaudeDrafts, saved: WorkspaceSettings): ClaudeCheck {
  const errors: ClaudeErrors = {};
  const patch: SettingsPatch = {};
  for (const field of CLAUDE_FIELDS) {
    const draft = drafts[field.key];
    if (draft === null || draft === undefined) continue;
    const parsed = parseWholeInRange(draft, field, field.unit);
    if (!parsed.ok) errors[field.key] = parsed.error;
    else if (parsed.value !== saved[field.key]) patch[field.key] = parsed.value;
  }
  if (Object.keys(errors).length > 0) return { ok: false, errors };
  return { ok: true, patch };
}

/** One `settings.set` with the changed Claude Code fields, only if something changed. */
export function saveClaude(
  workspace: string,
  drafts: ClaudeDrafts,
  saved: WorkspaceSettings,
  request: SettingsRequest,
): Promise<SaveOutcome<ClaudeErrors>> {
  return sendChecked(workspace, checkClaude(drafts, saved), request);
}
