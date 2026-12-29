// The order, the pages and the moves of a SelectList (SelectList.tsx), as plain functions: how a
// sort orders items, which rows a page holds, where focus goes at a page's edge, and where a drag
// or Alt+↑/↓ puts the moved items. A move is computed over the keys of each group in the caller's
// order (one group when the list is flat); the list never reorders itself, it hands the caller a
// `ReorderTarget`. No DOM here, so it is tested alone (test/listOrder.test.ts).

import { moveFocus } from "./virtual";

export type SortDirection = "ascending" | "descending";

/** A way the person may sort the list: its menu label and how two items compare (ascending). */
export interface SortOption<T> {
  id: string;
  label: string;
  /** Text compares with the locale (`Intl.Collator`), never by code point. */
  compare: (a: T, b: T) => number;
  /**
   * For a sort that reads the items sorted together (a tree's rows ordered by their subtree): the
   * compare over `items`, one group's, used instead of `compare`. Made once per group and sort.
   */
  compareIn?: (items: readonly T[]) => (a: T, b: T) => number;
}

/** How `option` compares two of `items`: its `compareIn` over them when it has one, else its `compare`; none without an option. */
export function compareOf<T>(option: SortOption<T> | undefined, items: readonly T[]): ((a: T, b: T) => number) | undefined {
  return option?.compareIn?.(items) ?? option?.compare;
}

/** The sort in force; null keeps the caller's order. */
export interface SortState {
  id: string;
  direction: SortDirection;
}

/** `items` ordered by `compare`, reversed for `descending`; equal items keep their order. */
export function sortItems<T>(items: readonly T[], compare: ((a: T, b: T) => number) | undefined, direction: SortDirection): readonly T[] {
  if (!compare) return items;
  const sign = direction === "descending" ? -1 : 1;
  return [...items].sort((a, b) => sign * compare(a, b));
}

/** The rows of the page shown: `from` included, `to` excluded, over the list's flat order. */
export interface PageWindow {
  /** 0-based, within the pages. */
  page: number;
  count: number;
  from: number;
  to: number;
}

/** The page `page` of `total` rows, `size` a page (none or under 1: one page of all), clamped to the pages. */
export function pageWindow(total: number, size: number | undefined, page: number): PageWindow {
  if (size === undefined || size < 1) return { page: 0, count: 1, from: 0, to: total };
  const count = Math.max(1, Math.ceil(total / size));
  const at = Math.min(count - 1, Math.max(0, Number.isNaN(page) ? 0 : Math.floor(page)));
  const from = at * size;
  return { page: at, count, from, to: Math.min(total, from + size) };
}

/** The page row `index` is on. */
export function pageOf(index: number, size: number | undefined): number {
  return size === undefined || size < 1 ? 0 : Math.floor(Math.max(0, index) / size);
}

/** The part of each group the page shows, as `[start, end)` within the group, from the groups' lengths. */
export function groupSlices(lengths: readonly number[], win: PageWindow): [number, number][] {
  let offset = 0;
  return lengths.map((n) => {
    const slice: [number, number] = [Math.min(n, Math.max(0, win.from - offset)), Math.min(n, Math.max(0, win.to - offset))];
    offset += n;
    return slice;
  });
}

/**
 * Where focus goes from row `at` (an index of the whole list, -1 for none) for a navigation key,
 * kept within the page; Page Down on the page's last row goes to the next page's first, Page Up
 * on its first row to the previous page's last. Null for another key.
 */
export function focusTarget(key: string, at: number, win: PageWindow, total: number, rowsInView: number): number | null {
  const local = at >= win.from && at < win.to ? at - win.from : -1;
  const lastLocal = win.to - win.from - 1;
  if (key === "PageDown" && local === lastLocal && win.to < total) return win.to;
  if (key === "PageUp" && local === 0 && win.from > 0) return win.from - 1;
  const to = moveFocus(key, local, win.to - win.from, rowsInView);
  return to === null ? null : win.from + to;
}

/** Where moved items go: into group `group` (0 when flat), at `index` among its items once the moved ones are taken out. */
export interface ReorderTarget {
  group: number;
  index: number;
  /** The item they go before; null at the group's end. */
  before: string | null;
}

export type DropSide = "before" | "after";

type Groups = readonly (readonly string[])[];

/** The groups' keys once `keys` (in list order) are moved to `to`. */
export function applyMove(groups: Groups, keys: readonly string[], to: ReorderTarget): string[][] {
  const moving = new Set(keys);
  const out = groups.map((g) => g.filter((k) => !moving.has(k)));
  out[to.group]?.splice(to.index, 0, ...keys);
  return out;
}

const groupOf = (groups: Groups, key: string) => groups.findIndex((g) => g.includes(key));

const rest = (groups: Groups, group: number, moving: ReadonlySet<string>) => (groups[group] ?? []).filter((k) => !moving.has(k));

/** The target, or null when the move would leave every group as it is. */
function targetOf(groups: Groups, keys: readonly string[], group: number, index: number): ReorderTarget | null {
  const to = { group, index, before: rest(groups, group, new Set(keys))[index] ?? null };
  const after = applyMove(groups, keys, to);
  const same = after.every((g, i) => { const was = groups[i] ?? []; return g.length === was.length && g.every((k, j) => k === was[j]); });
  return same ? null : to;
}

/** Whether `keys` may go into `group`: always across groups, else only when they all are in it. */
const mayEnter = (groups: Groups, keys: readonly string[], group: number, across: boolean) =>
  across || keys.every((k) => groupOf(groups, k) === group);

/** `keys` dropped on the `side` half of row `over`; null when that changes nothing, or crosses a group not allowed. */
export function dropTarget(groups: Groups, keys: readonly string[], over: string, side: DropSide, across: boolean): ReorderTarget | null {
  if (keys.length === 0 || keys.includes(over)) return null;
  const group = groupOf(groups, over);
  if (group < 0 || !mayEnter(groups, keys, group, across)) return null;
  const index = rest(groups, group, new Set(keys)).indexOf(over) + (side === "after" ? 1 : 0);
  return targetOf(groups, keys, group, index);
}

/**
 * Alt+↑ (`-1`) or Alt+↓ (`1`): `keys` (in list order) go together past the next item that is not
 * moved, gathering where they are scattered. At a group's edge they go to the end of the group
 * before or the start of the next with `across`, else they stay. Null when nothing would change.
 */
export function stepTarget(groups: Groups, keys: readonly string[], step: -1 | 1, across: boolean): ReorderTarget | null {
  const lead = step < 0 ? keys[0] : keys.at(-1);
  if (lead === undefined) return null;
  const group = groupOf(groups, lead);
  if (group < 0 || !mayEnter(groups, keys, group, across)) return null;
  const moving = new Set(keys);
  const others = rest(groups, group, moving);
  // The slot just after `lead` among the items not moved: as many of them as come before it.
  const slot = (groups[group] ?? []).slice(0, groups[group]?.indexOf(lead)).filter((k) => !moving.has(k)).length;
  if (step < 0) {
    if (slot > 0) return targetOf(groups, keys, group, slot - 1);
    if (across && group > 0) return targetOf(groups, keys, group - 1, rest(groups, group - 1, moving).length);
    return targetOf(groups, keys, group, 0);
  }
  if (slot < others.length) return targetOf(groups, keys, group, slot + 1);
  if (across && group < groups.length - 1) return targetOf(groups, keys, group + 1, 0);
  return targetOf(groups, keys, group, others.length);
}
