// The words of prepared conversations (wiki: Prepared conversations): the failed render's toast, the
// New menu's lines, and the note a new conversation shows when its setup named what the workspace lacks.
// English catalogue in the pattern of conversationStrings.ts (the shell has no i18n layer yet).

import { fill } from "./catalog";

const EN = {
  "note.agent": "Agent {wanted} is not in this workspace: the default, {used}, was used.",
  "note.provider": "Provider {wanted} is not configured here: the default, {used}, was used.",
  "note.model": "Model {wanted} is not offered here: the default, {used}, was used.",
  "note.label": "Setup replaced",
  "note.dismiss": "Dismiss",
  /** A toast when the core could not render the template (a fact the place lacks, a syntax error). */
  "failed": "The prompt could not be filled in: {message}",
  "failed.line": "The prompt could not be filled in, line {line}: {message}",
  /** The ▾ part of ＋ New in the conversation list. */
  "newmenu.label": "New from a prepared conversation",
  "newmenu.head": "Prepared conversations",
  "newmenu.asks.one": "asks 1 thing",
  "newmenu.asks": "asks {count} things",
  "newmenu.dialog": "opens a dialog",
  "newmenu.composer": "opens in the composer",
  "newmenu.manage": "Manage…",
  /** The wand button's accessible name. */
  "wand.label": "Start a prepared conversation",
  /** Its tooltip when the place has one preset. */
  "wand.one": "Start a prepared conversation: {title}",
  /** The code editor's wand, under a selection. */
  "wand.lines": "Start a prepared conversation about lines {lines}",
  /** The head of the wand's list. */
  "wand.head": "Prepared conversations",
  /** A preset's `detail` when the place lacks a fact its prompt names. */
  "needs": "needs {facts}",
  /** Where a preset comes from, for the person's own. */
  "from.own": "you",
  /** The block of the person's own presets in a right-click menu. */
  "block.own": "Papote",
  /** A setup's effort in the wand's list. */
  "effort": "{effort} effort",
} as const;

export type PreparedStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function prt(key: PreparedStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
