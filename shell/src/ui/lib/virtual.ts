// The arithmetic of a virtual list (wiki: Remote rendering, "Virtual lists"; Frontend performance
// principles, 12): which rows are in view, which range to ask the view for, where focus moves on a
// key, what a click or a key does to the selection, and where to scroll to show a row. No DOM
// here, so it is tested alone; VirtualList.tsx draws with it.

import type { Density, ScrollAlign } from "@papote/plugin";

/** A row's height in CSS pixels, by density: the shell's, never the view's. */
export const ROW_HEIGHT: Record<Density, number> = { compact: 22, regular: 28 };

/** Rows drawn beyond those in view on each side, so a small scroll shows no blank. */
export const DRAWN_EXTRA = 6;

export interface ListWindow {
  /** The rows in view: `first` included, `last` excluded. */
  first: number;
  last: number;
  /** The range the view is asked for: the rows in view and about one screen on each side. */
  from: number;
  to: number;
}

/** The rows in view and the range to ask for, for a scroll position. */
export function windowOf(scrollTop: number, viewport: number, rowHeight: number, count: number): ListWindow {
  const n = Math.max(0, Math.floor(count));
  if (n === 0 || rowHeight <= 0) return { first: 0, last: 0, from: 0, to: 0 };
  const first = Math.min(n, Math.max(0, Math.floor(scrollTop / rowHeight)));
  const shown = Math.max(1, Math.ceil(viewport / rowHeight));
  const last = Math.min(n, first + shown + 1);
  return { first, last, from: Math.max(0, first - shown), to: Math.min(n, last + shown) };
}

/** The rows drawn: those in view and {@link DRAWN_EXTRA} on each side, within the list. */
export function drawnIndexes(win: ListWindow, count: number): number[] {
  const from = Math.max(0, win.first - DRAWN_EXTRA);
  const to = Math.min(Math.max(0, count), win.last + DRAWN_EXTRA);
  const out: number[] = [];
  for (let i = from; i < to; i += 1) out.push(i);
  return out;
}

/** Where focus goes from `from` for a navigation key (no wrapping); null for another key. `page`: rows in view. */
export function moveFocus(key: string, from: number, count: number, page: number): number | null {
  if (count <= 0) return null;
  const at = from < 0 ? -1 : Math.min(from, count - 1);
  const step = Math.max(1, page - 1);
  let to: number;
  switch (key) {
    case "ArrowDown": to = at + 1; break;
    case "ArrowUp": to = at < 0 ? 0 : at - 1; break;
    case "Home": to = 0; break;
    case "End": to = count - 1; break;
    case "PageDown": to = at + step; break;
    case "PageUp": to = at - step; break;
    default: return null;
  }
  return Math.min(count - 1, Math.max(0, to));
}

export interface SelectionInput {
  selected: readonly string[];
  /** Where the last plain or Ctrl selection was: a Shift range starts there. */
  anchor: number | null;
  index: number;
  key: string;
  /** `ctrl` toggles one row, `shift` takes the range from the anchor; both add the range. */
  ctrl: boolean;
  shift: boolean;
  multiselect: boolean;
  /** The key of row `i` if the shell holds it. */
  keyAt: (i: number) => string | undefined;
}

/** The selection after a click or a key on row `index`, and the anchor after it. */
export function selectionAfter(input: SelectionInput): { selected: string[]; anchor: number } {
  if (!input.multiselect || (!input.ctrl && !input.shift)) return { selected: [input.key], anchor: input.index };
  if (!input.shift) {
    const has = input.selected.includes(input.key);
    return { selected: has ? input.selected.filter((k) => k !== input.key) : [...input.selected, input.key], anchor: input.index };
  }
  const anchor = input.anchor ?? input.index;
  const lo = Math.min(anchor, input.index);
  const hi = Math.max(anchor, input.index);
  const range: string[] = [];
  for (let i = lo; i <= hi; i += 1) {
    const k = i === input.index ? input.key : input.keyAt(i);
    if (k !== undefined) range.push(k);
  }
  const selected = input.ctrl ? [...input.selected, ...range.filter((k) => !input.selected.includes(k))] : range;
  return { selected, anchor };
}

/** The scroll position that shows row `index` as `align` asks; null when `nearest` needs no move. */
export function scrollTopFor(index: number, align: ScrollAlign, scrollTop: number, viewport: number, rowHeight: number): number | null {
  const top = index * rowHeight;
  const bottom = top + rowHeight;
  switch (align) {
    case "start": return Math.max(0, top);
    case "center": return Math.max(0, top - (viewport - rowHeight) / 2);
    case "nearest":
      if (top < scrollTop) return Math.max(0, top);
      if (bottom > scrollTop + viewport) return Math.max(0, bottom - viewport);
      return null;
  }
}

/** A `scrollTo`'s align, `nearest` for anything else. */
export function alignOf(value: unknown): ScrollAlign {
  return value === "start" || value === "center" ? value : "nearest";
}

/**
 * The row above `index` with a smaller depth (its folder), among the rows the shell holds; null
 * at the top or when a row between is not held (the parent is not known then).
 */
export function parentIndex(index: number, depthAt: (i: number) => number | undefined): number | null {
  const depth = depthAt(index);
  if (depth === undefined || depth <= 0) return null;
  for (let i = index - 1; i >= 0; i -= 1) {
    const d = depthAt(i);
    if (d === undefined) return null;
    if (d < depth) return i;
  }
  return null;
}

/**
 * Type-ahead among held rows: the first after `from` (wrapping) whose label starts with `typed`,
 * case and accents aside; null when none of them does.
 */
export function typeaheadAmong(held: readonly number[], from: number, typed: string, labelAt: (i: number) => string): number | null {
  const want = fold(typed);
  if (want === "" || held.length === 0) return null;
  const sorted = [...held].sort((a, b) => a - b);
  const start = sorted.findIndex((i) => i > from);
  for (let n = 0; n < sorted.length; n += 1) {
    const i = sorted[(Math.max(start, 0) + n) % sorted.length];
    if (i !== undefined && fold(labelAt(i)).startsWith(want)) return i;
  }
  return null;
}

function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLocaleLowerCase();
}

/**
 * At most this many rows are drawn: a scroll area taller than about 15 million pixels breaks in
 * some engines (Firefox's limit is near 17.9 million), and 500,000 regular rows are 14 million.
 */
export const MAX_ROWS = 500_000;

/** A list or tree prop that is a row count: a whole number from 0 up to {@link MAX_ROWS}, else 0. */
export function countOf(value: unknown): number {
  const n = typeof value === "number" ? value : Number.NaN;
  return Number.isInteger(n) && n > 0 ? Math.min(n, MAX_ROWS) : 0;
}

/** A key on a virtual list, and the state it lands in. `ctrl` and `meta` as the event has them. */
export interface ListKeyInput {
  key: string;
  ctrl: boolean;
  meta: boolean;
  shift: boolean;
  alt: boolean;
  /** The focused index, -1 for none. */
  at: number;
  count: number;
  /** Rows in view. */
  page: number;
  tree: boolean;
  multiselect: boolean;
  typeahead: boolean;
  /** The caller holds the focused row. */
  held: boolean;
  /** A type-ahead search is under way (Space then types a space). */
  typing: boolean;
}

/** What a key does on a virtual list (Menu and the caller's own keys aside); null: not the list's. */
export type ListKeyAction =
  | { kind: "move"; to: number; select: boolean; extend: boolean }
  | { kind: "tree" }
  | { kind: "activate" }
  | { kind: "select"; extend: boolean }
  | { kind: "typeahead" }
  | null;

export function listKeyAction(k: ListKeyInput): ListKeyAction {
  const ctrl = k.ctrl || k.meta;
  const extend = k.multiselect && k.shift;
  const to = moveFocus(k.key, k.at, k.count, k.page);
  // Ctrl moves focus alone in a multiselect list; otherwise the selection follows.
  if (to !== null && !k.alt) return { kind: "move", to, select: !(k.multiselect && ctrl && !k.shift), extend };
  if (k.alt) return null;
  if (k.held && k.tree && (k.key === "ArrowRight" || k.key === "ArrowLeft") && !ctrl) return { kind: "tree" };
  if (k.key === "Enter" && k.held) return { kind: "activate" };
  if (k.key === " " && k.at >= 0 && !k.typing) return { kind: "select", extend };
  if (k.typeahead && k.key.length === 1 && !ctrl && (k.key !== " " || k.typing)) return { kind: "typeahead" };
  return null;
}
