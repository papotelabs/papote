// What the person set in a terminal (wiki: Terminal widget): its zoom and its find bar, kept per
// session (editor/keptWidget.ts's id), so a tab switch or a reload finds them as they were left.
// The zoom is kept as a step from the view's `fontSize`, which stays the view's: a view that
// changes it resets the zoom. Find's query is typed text: a draft, written 300 ms after the last
// change. The screen and its scrollback are the server's (session.ts), not kept here.

import { TERMINAL_FONT_SIZE, type TerminalMatchOptions } from "@papote/plugin";
import { keptRead, keptStore } from "../state/kept";
import type { FindState } from "./find";

/** The longest find query kept. */
const MAX_QUERY = 2000;
const SPAN = TERMINAL_FONT_SIZE.max - TERMINAL_FONT_SIZE.min;

const keptZoom = keptStore("terminal.zoom", 0, keptRead.number(-SPAN, SPAN), { scope: "workspace", max: 100 });

const bool = (v: unknown): v is boolean => typeof v === "boolean";

/** A kept find bar, checked: undefined for anything else. */
export function readTerminalFind(value: unknown): FindState | undefined {
  if (typeof value !== "object" || value === null) return undefined;
  const v = value as Record<string, unknown>;
  const o = v.options as Record<string, unknown> | null | undefined;
  if (!bool(v.open) || typeof v.query !== "string" || v.query.length > MAX_QUERY || typeof o !== "object" || o === null) return undefined;
  if (!bool(o.caseSensitive) || !bool(o.wholeWord) || !bool(o.regexp)) return undefined;
  const options: TerminalMatchOptions = { caseSensitive: o.caseSensitive, wholeWord: o.wholeWord, regexp: o.regexp };
  return { open: v.open, query: v.query, options };
}

const keptFind = keptStore<FindState | null>("terminal.find", null, readTerminalFind, { scope: "workspace", max: 100, draft: true });

const clampSize = (n: number): number => Math.min(TERMINAL_FONT_SIZE.max, Math.max(TERMINAL_FONT_SIZE.min, n));

/** The font size a terminal starts at: the view's `base`, moved by the zoom kept for `id`. */
export function keptFontSize(id: string | null, base: number): number {
  return id === null ? base : clampSize(base + keptZoom.get(id));
}

/** Keeps the zoom: `size` against the view's `base` (the same: nothing kept). */
export function keepFontSize(id: string | null, size: number, base: number): void {
  if (id === null) return;
  if (size === base) keptZoom.forget(id);
  else keptZoom.set(id, size - base);
}

/** The find bar kept for `id`; undefined when none. */
export function keptTerminalFind(id: string | null): FindState | undefined {
  return id === null ? undefined : (keptFind.get(id) ?? undefined);
}

/** Keeps the find bar as it is now; closed with no query, nothing is kept. */
export function keepTerminalFind(id: string | null, state: FindState): void {
  if (id === null) return;
  if (!state.open && state.query === "") keptFind.forget(id);
  else keptFind.set(id, { open: state.open, query: state.query, options: { ...state.options } });
}
