// The selection of a SelectList (SelectList.tsx), as plain functions over the list's item keys:
// what a click, Space, a Shift+arrow, Ctrl+A or Escape does to the selected keys and the anchor.
// The anchor is a key, not an index, so a list that reorders (the conversations, newest first)
// keeps it. The row arithmetic is virtual.ts's `selectionAfter`, shared with VirtualList. No DOM
// here, so it is tested alone (test/selection.test.ts).

import { selectionAfter } from "./virtual";

export interface Selection {
  /** The selected keys, in the list's order. */
  selected: readonly string[];
  /** Where the last plain, Ctrl or Space selection was: a Shift range starts there. */
  anchor: string | null;
}

/** `toggle`: Ctrl (Cmd on macOS) adds or removes one item; `range`: Shift takes the range from the anchor. */
export interface PickMods {
  toggle: boolean;
  range: boolean;
}

export const NO_SELECTION: Selection = { selected: [], anchor: null };

/** `selected` in the order of `keys`, without the keys no longer listed. */
export function inListOrder(keys: readonly string[], selected: Iterable<string>): string[] {
  const want = new Set(selected);
  if (want.size === 0) return [];
  return keys.filter((k) => want.has(k));
}

/** The selection after a click or Space on `keys[index]`; unchanged for an index outside the list. */
export function pick(keys: readonly string[], sel: Selection, index: number, mods: PickMods, multiple: boolean): Selection {
  const key = keys[index];
  if (key === undefined) return sel;
  const anchorAt = sel.anchor === null ? -1 : keys.indexOf(sel.anchor);
  const next = selectionAfter({
    selected: sel.selected,
    anchor: anchorAt < 0 ? null : anchorAt,
    index,
    key,
    ctrl: mods.toggle,
    shift: mods.range,
    multiselect: multiple,
    keyAt: (i) => keys[i],
  });
  return { selected: inListOrder(keys, next.selected), anchor: keys[next.anchor] ?? key };
}

/**
 * Shift+arrow from `from` to `to`: the range from the anchor to `to`. With no anchor in the list, or
 * nothing selected (a selection cleared from outside leaves a stale anchor), the item focus left is
 * the anchor. A single-select list selects `to` alone.
 */
export function extend(keys: readonly string[], sel: Selection, from: number, to: number, multiple: boolean): Selection {
  if (!multiple) return pick(keys, sel, to, { toggle: false, range: false }, false);
  const anchored = sel.anchor !== null && sel.selected.length > 0 && keys.includes(sel.anchor);
  const anchor = anchored ? sel.anchor : keys[from] ?? null;
  return pick(keys, { selected: sel.selected, anchor }, to, { toggle: false, range: true }, true);
}

/** Ctrl+A: every item, the anchor kept. */
export function selectAll(keys: readonly string[], sel: Selection): Selection {
  return { selected: [...keys], anchor: sel.anchor };
}

/** Whether two selections hold the same keys in the same order. */
export function sameKeys(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && a.every((k, i) => k === b[i]);
}
