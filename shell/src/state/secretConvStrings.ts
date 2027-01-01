// The words of secret conversations (wiki: Secret conversations): the New menu's item, the badge,
// the notice at the start, the confirmation before one is closed. English catalogue in the pattern
// of conversationStrings.ts.

import { catalogue } from "./catalog";

const EN = {
  /** The badge on a secret conversation's row and header. */
  "badge": "Secret",
  "badge.child": "Secret · child",
  /** Said to a screen reader and on hover where the lock stands. */
  "note": "Secret conversation: kept in memory only, gone when Papote restarts",
  "menu.label": "New conversation menu",
  "menu.plain": "New conversation",
  "menu.secret": "New secret conversation",
  "menu.secretDetail": "Kept in memory only, gone at restart.",
  "start.failed": "The secret conversation could not be started: {message}",
  /** The backend's notice at the start of a secret conversation, drawn as a warning. */
  "notice.title": "This conversation is secret",
  "notice.note": "Written by Papote, not by you",
  "close.title": "Close “{title}”?",
  "close.untitled": "Close this secret conversation?",
  "close.body": "Its content is wiped for good: nothing was saved, so it cannot be reopened or recovered.",
  "close.children.one": "Its child conversation is wiped with it. A turn in progress is stopped.",
  "close.children.other": "Its {count} child conversations are wiped with it. A turn in progress is stopped.",
  "close.stopped": "A turn in progress is stopped.",
  "close.keep": "Keep open",
  "close.wipe": "Close and wipe",
  /** The toast after a secret conversation was ended: it is gone for good, so no title and no Undo. */
  "wiped.one": "Secret conversation wiped",
  "wiped.other": "{count} secret conversations wiped",
  "close.failed": "The secret conversation could not be closed: {message}",
} as const;

export type SecretConvStringKey = keyof typeof EN;

const words = catalogue(EN);
/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const scv = words.t;
/** The text of `base`'s plural form for `count`. */
export const scvCount = words.count;
