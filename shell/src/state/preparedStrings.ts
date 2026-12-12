// The words of prepared conversations (wiki: Prepared conversations): the lines a cut prompt ends
// with, and the note a new conversation shows when its setup named what the workspace lacks.
// English catalogue in the pattern of conversationStrings.ts (the shell has no i18n layer yet).

import { fill } from "./catalog";

const EN = {
  /** Ends a cut selection, and a prompt cut at its limit. */
  "cut": "(cut: {count} more characters)",
  "note.agent": "Agent {wanted} is not in this workspace: the default, {used}, was used.",
  "note.provider": "Provider {wanted} is not configured here: the default, {used}, was used.",
  "note.model": "Model {wanted} is not offered here: the default, {used}, was used.",
  "note.label": "Setup replaced",
  "note.dismiss": "Dismiss",
  /** A toast when the facts the preset needs vanished between the menu and the click. */
  "missing": "This preset needs {facts}, which this place no longer gives.",
  "malformed": "This preset's prompt has a malformed brace.",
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
