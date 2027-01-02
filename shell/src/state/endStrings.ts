// The words of the end dialog, its menu items and the choice card (state/conversationEnd.ts,
// ui/dock/EndDialog.tsx), by key: the shell has no i18n layer yet (wiki: UI component guidelines,
// "What exists"); catalog.ts fills them. Nothing is concatenated.

import { catalogue } from "./catalog";

const EN = {
  "item": "{title}…",
  "loading": "Reading what this would do…",
  "planFailed": "What this would do could not be read: {message}",
  "retry": "Retry",
  "pluginsFailed": "What this card's choices do could not be read: {message}",
  "blockers": "This cannot be done yet",
  "warnings": "Warnings",
  "required": "{field} first",
  "cancel": "Cancel",
  "working": "Ending…",
  "fromCard": "The agent waits on this choice: Cancel tells it nothing was done.",
  "cancelFailed": "The card could not be answered: {message}",
  "choice.cancel": "Cancel…",
  "picked.action": "✓ {choice}: {action}",
  "ended": "The conversation has ended.",
  "nowLoses": "Nothing was done: the folder now holds unsaved work, and {action} deletes it.",
  "notChecked": "Nothing was done: whether the folder holds unsaved work could not be checked, and {action} deletes any. {message}",
  "settled.label": "{action}: done",
} as const;

export type EndStringKey = keyof typeof EN;

const strings = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const et = strings.t;
