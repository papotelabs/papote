// The Review's keyboard, without the view. Over the whole review (the pane and the screen, each
// marked as the focus scope `git.review`), the keys are the manifest's commands (`shell.command`
// with an `event`): the shell runs them only while focus is in that scope, never while typing in a
// field, and sends the event to every view of the plugin, so the pane and the screen both hear
// each key. The screen acts on v, n, j and k (the file shown), the pane on / (its filter). In the
// list itself, j and k (and the arrows) move its cursor, as the tree's own keys; Enter opens.

import type { Mods } from "@papote/plugin/view";

/** What a command's key asks: the file shown viewed and the next one, the next not viewed, the next or previous file, the filter. */
export type ReviewKey = "viewed" | "skip" | "next" | "previous" | "filter";

/** The commands' events (plugin.json's `shell.command`), by what they ask. */
export const KEY_EVENTS: Readonly<Record<ReviewKey, string>> = {
  viewed: "review-viewed",
  skip: "review-skip",
  next: "review-next",
  previous: "review-previous",
  filter: "review-filter",
};

export type KeyAction = "down" | "up";

const ACTIONS: Readonly<Record<string, KeyAction>> = { j: "down", ArrowDown: "down", k: "up", ArrowUp: "up" };

/** The keys the list asks for itself; the others reach the commands. Enter is the list's own `activate`. */
export const REVIEW_KEYS: string[] = Object.keys(ACTIONS);

/** What a key of the list does; null for a key with no action or held with Ctrl, Alt or ⌘. */
export function keyAction(name: string, mods: Pick<Mods, "ctrl" | "alt" | "meta">): KeyAction | null {
  if (mods.ctrl || mods.alt || mods.meta) return null;
  return Object.hasOwn(ACTIONS, name) ? (ACTIONS[name] ?? null) : null;
}
