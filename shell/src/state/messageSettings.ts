// Settings › This workspace › Messages: how long an agent's `papote.send_message` with `wait`
// waits for the other conversation's answer, read as typed and checked as `settings.set` will. The
// range and default are the server's (crates/papote-core/src/send_message_wait.rs,
// `MESSAGE_WAIT_MINUTES_RANGE`), which refuses anything outside them. Pure: the view and the tests
// share it. Built on fieldLimits.ts, as claudeSettings.ts is.

import type { WorkspaceSettings } from "@bindings/WorkspaceSettings";
import { wholeFields, type FieldCheck, type FieldDrafts, type FieldErrors, type WholeField } from "./fieldLimits";
import { sendChecked, type SaveOutcome, type SettingsRequest } from "./settingsForm";

/** The settings fields this section edits. */
export type MessageKey = "messageWaitMinutes";

export type MessageField = WholeField<MessageKey>;

/** The fields in the order the page shows them. */
export const MESSAGE_FIELDS: readonly MessageField[] = [
  { key: "messageWaitMinutes", min: 1, max: 240, default: 10, unit: { one: "minute", many: "minutes" } },
];

const fields = wholeFields(MESSAGE_FIELDS, "Messages");

/** Whether a field's draft is its default (the Reset button is then disabled). */
export const isMessageDefault = fields.isDefault;

export type MessageDrafts = FieldDrafts<MessageKey>;
export type MessageErrors = FieldErrors<MessageKey>;
export type MessageCheck = FieldCheck<MessageKey>;

/** Checks the fields; the patch holds only those that differ from what is saved. */
export function checkMessages(drafts: MessageDrafts, saved: WorkspaceSettings): MessageCheck {
  const { values, errors } = fields.parse(MESSAGE_FIELDS.map((f) => f.key), drafts);
  if (Object.keys(errors).length > 0) return { ok: false, errors };
  return { ok: true, patch: fields.patchOf(values, saved) };
}

/** One `settings.set` with the changed Messages fields, only if something changed. */
export function saveMessages(
  workspace: string,
  drafts: MessageDrafts,
  saved: WorkspaceSettings,
  request: SettingsRequest,
): Promise<SaveOutcome<MessageErrors>> {
  return sendChecked(workspace, checkMessages(drafts, saved), request);
}
