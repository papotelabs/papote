// Settings › This workspace › Claude Code: the provider's four limits, read as typed and checked
// as `settings.set` will. The ranges and defaults are the server's
// (crates/papote-core/src/claude_limits.rs), which refuses anything outside them. Pure: the view
// and the tests share it. Built on fieldLimits.ts, as commandSettings.ts is.

import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { wholeFields, type FieldCheck, type FieldDrafts, type FieldErrors, type WholeField } from "./fieldLimits";
import { sendChecked, type SaveOutcome, type SettingsRequest } from "./settingsForm";

/** The settings fields this section edits. */
export type ClaudeKey = "claudeStartSeconds" | "claudeIdleMinutes" | "claudeMaxProcesses" | "claudeMaxMemoryMb";

export type ClaudeField = WholeField<ClaudeKey>;

/** The fields in the order the page shows them. */
export const CLAUDE_FIELDS: readonly ClaudeField[] = [
  { key: "claudeStartSeconds", min: 5, max: 600, default: 60, unit: { one: "second", many: "seconds" } },
  { key: "claudeIdleMinutes", min: 1, max: 240, default: 10, unit: { one: "minute", many: "minutes" } },
  { key: "claudeMaxProcesses", min: 1, max: 16, default: 4, unit: { one: "process", many: "processes" } },
  { key: "claudeMaxMemoryMb", min: 512, max: 32768, default: 4096, unit: { one: "MB", many: "MB" } },
];

const fields = wholeFields(CLAUDE_FIELDS, "Claude Code");

/** The field of `key`. */
export const claudeField = fields.field;
/** Whether a field's draft is its default (the Reset button is then disabled). */
export const isClaudeDefault = fields.isDefault;

export type ClaudeDrafts = FieldDrafts<ClaudeKey>;
export type ClaudeErrors = FieldErrors<ClaudeKey>;
export type ClaudeCheck = FieldCheck<ClaudeKey>;

/** Checks the fields; the patch holds only those that differ from what is saved. */
export function checkClaude(drafts: ClaudeDrafts, saved: WorkspaceSettings): ClaudeCheck {
  const { values, errors } = fields.parse(CLAUDE_FIELDS.map((f) => f.key), drafts);
  if (Object.keys(errors).length > 0) return { ok: false, errors };
  return { ok: true, patch: fields.patchOf(values, saved) };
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
