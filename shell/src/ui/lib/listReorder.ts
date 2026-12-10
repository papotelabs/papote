// Moving a row of a virtual list (VirtualList.tsx's `onReorder`): a drag (rowDrag.ts) or Alt+↑/↓
// on the focused row asks the caller to move it, one row at a time. The caller (the view) owns
// the order: nothing moves here. Once the caller holds the row at its new index, the move is said
// aloud and `landed` brings the focus there (rowMove.ts).

import { createEffect, createSignal, untrack } from "solid-js";
import type { RowRef } from "@papote/plugin";
import { lt } from "./listStrings";
import { createRowDrag } from "./rowDrag";
import { dropIndex, rowMoveSettled, stepIndex, type PendingRowMove } from "./rowMove";

export interface ListReorderOptions {
  enabled: () => boolean;
  count: () => number;
  /** The index of the held row `key`. */
  indexOfKey: (key: string) => number | undefined;
  onReorder: (row: RowRef, to: number) => void;
  /** The moved row is held at its new index: focus it. */
  landed: (index: number) => void;
}

export function createListReorder(o: ListReorderOptions) {
  const [pending, setPending] = createSignal<PendingRowMove | null>(null);
  const [said, setSaid] = createSignal("");
  const move = (row: RowRef, to: number) => {
    setPending({ key: row.key, to });
    o.onReorder(row, to);
  };
  createEffect(() => {
    const p = pending();
    if (!p || !rowMoveSettled(p, o.indexOfKey)) return;
    untrack(() => {
      setPending(null);
      setSaid(lt("row.moved", { position: p.to + 1, total: o.count() }));
      o.landed(p.to);
    });
  });
  const drag = createRowDrag({
    enabled: o.enabled,
    moving: (key) => [key],
    item: "[data-key]",
    target: (keys, over, side) => {
      const from = keys[0] === undefined ? undefined : o.indexOfKey(keys[0]);
      const at = o.indexOfKey(over);
      const to = from === undefined || at === undefined ? null : dropIndex(from, at, side, o.count());
      return to === null ? null : { group: 0, index: to, before: side === "before" ? over : null };
    },
    drop: (keys, to) => {
      const key = keys[0];
      const from = key === undefined ? undefined : o.indexOfKey(key);
      if (key !== undefined && from !== undefined) move({ key, index: from }, to.index);
    },
  });
  /** Alt+↑/↓ on `current`: answers true when the key is the move's (taken, even at an end). */
  const byKey = (e: KeyboardEvent, current: RowRef | null): boolean => {
    if (!o.enabled() || current === null || !e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return false;
    if (e.key !== "ArrowUp" && e.key !== "ArrowDown") return false;
    const to = stepIndex(current.index, e.key === "ArrowUp" ? -1 : 1, o.count());
    if (to !== null) move(current, to);
    return true;
  };
  return { drag, said, byKey };
}
