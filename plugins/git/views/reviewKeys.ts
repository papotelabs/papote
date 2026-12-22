// The Review's keyboard, without the view: the keys the list asks the shell for, and what each
// does. They are sent only while focus is in the list, never from a text field (the filter is
// outside the keyed list).

import type { Mods } from "@papote/plugin/view";

export type KeyAction = "down" | "up" | "toggle" | "next" | "filter";

const ACTIONS: Readonly<Record<string, KeyAction>> = {
  j: "down",
  ArrowDown: "down",
  k: "up",
  ArrowUp: "up",
  v: "toggle",
  n: "next",
  "/": "filter",
};

/** The keys the list asks for. Enter is the list's own `activate`. */
export const REVIEW_KEYS: string[] = Object.keys(ACTIONS);

/** What a key does; null for a key with no action or held with Ctrl, Alt or ⌘. */
export function keyAction(name: string, mods: Pick<Mods, "ctrl" | "alt" | "meta">): KeyAction | null {
  if (mods.ctrl || mods.alt || mods.meta) return null;
  return Object.hasOwn(ACTIONS, name) ? (ACTIONS[name] ?? null) : null;
}
