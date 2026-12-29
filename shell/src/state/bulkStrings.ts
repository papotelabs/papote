// The words of the row menu's bulk items, its delete dialog and toast, by key, in one place (the
// shell has no i18n layer yet: wiki, UI component guidelines, "What exists"). A count picks its
// plural form by the locale's rules (catalog.ts); nothing is concatenated.

import { catalogue } from "./catalog";

const EN = {
  "done.one": "Mark {count} conversation done",
  "done.other": "Mark {count} conversations done",
  "reopen.one": "Reopen {count} conversation",
  "reopen.other": "Reopen {count} conversations",
  "ended.one": "End {count} conversation",
  "ended.other": "End {count} conversations",
  "delete.one": "Delete {count} conversation…",
  "delete.other": "Delete {count} conversations…",
  "move.one": "Move {count} conversation to a workspace…",
  "move.other": "Move {count} conversations to a workspace…",
  "endNone": "End conversations",
  "deleteNone": "Delete conversations…",
  "moveNone": "Move to a workspace…",
  "learnNone": "Learn from them",
  "learn": "Learn from {count}",
  "of": "{count} of {total} selected",
  "why.stop": "stop them first",
  "why.answer": "answer them first",
  "why.stopOrAnswer": "stop or answer them first",
  "why.move": "none can move now: reopen it or wait",
  "why.ownEnd": "each ends from its own menu: its working folder has end actions",
  "fail.done": "{failed} of {count} could not be marked done: {message}",
  "fail.reopen": "{failed} of {count} could not be reopened: {message}",
  "fail.ended": "{failed} of {count} could not be ended: {message}",
  "fail.delete": "{failed} of {count} could not be deleted: {message}",
  "fail.move": "{failed} of {count} could not be moved: {message}",
  "confirm.title.one": "Delete {count} conversation?",
  "confirm.title.other": "Delete {count} conversations?",
  "confirm.body": "They leave the list now, with their messages. The toast that follows offers Undo for a few seconds.",
  "confirm.cancel": "Cancel",
  "confirm.delete": "Delete",
  "toast.deleted.one": "{count} conversation deleted",
  "toast.deleted.other": "{count} conversations deleted",
  "toast.restoreFailed": "{failed} of {count} could not be restored: {message}",
  "toast.ended.one": "{count} conversation ended",
  "toast.ended.other": "{count} conversations ended",
  "toast.reopenFailed": "{failed} of {count} could not be put back: {message}",
  "moveTo": "Move {count} to",
  "menuLabel": "Selected conversations",
  "moveNote": "Their messages, cost and model stay. From the next step they get the workspace's plugins. They cannot be moved back.",
} as const;

export type BulkStringKey = keyof typeof EN;
/** The keys that come in a `one` and an `other` form. */
type Plural<K extends string> = K extends `${infer P}.one` ? P : never;
export type BulkPluralKey = Plural<BulkStringKey>;

const strings = catalogue(EN);

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const bt = strings.t;

/** `key`'s sentence for `count`, in the plural form English picks. */
export function btCount(key: BulkPluralKey, count: number, values: Record<string, string | number> = {}): string {
  return strings.count(key, count, values);
}
