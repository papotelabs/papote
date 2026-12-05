// Serving a virtual list's rows (wiki: Remote rendering, "Virtual lists"): the shell asks for a
// range with `range { from, to }`, the view inserts the rows it does not hold yet and removes the
// ones it was last told are out of range, beyond a margin of its own. This keeps the bookkeeping
// (which row is which child, so `remove` gets the right position) out of every view.
//
//   const rows = virtualRows(view, () => files.length, (i) => view.el("ui-list-item", { index: i, key: files[i], label: files[i] }));
//   const list = view.el("ui-list", { count: files.length, label: "Files" }, [], {
//     range: (r) => view.send(...rows.range(r.from, r.to)),
//   });
//   rows.attach(list);

import type { MutationRecord, WireElement } from "../protocol.js";
import type { ElementNode } from "./view.js";

/** What the helper needs of a view: building the records. */
export interface RowRecords {
  insert(parent: WireElement, index: number, node: WireElement): MutationRecord;
  remove(parent: WireElement, index: number): MutationRecord;
}

export interface VirtualRows {
  /** The list (or tree) the rows go in; call once, after building it. */
  attach(list: ElementNode<"ui-list" | "ui-tree">): void;
  /** The records for a `range` event: rows outside it (and the margin) go, missing ones come. */
  range(from: number, to: number): MutationRecord[];
  /**
   * The rows changed (a folder expanded, a file added, a new search): every held row is removed
   * and the last range drawn again from `row`. Send it with the list's new `count`.
   */
  refresh(): MutationRecord[];
  /** Row `index` changed alone (renamed, a new badge): replaced if held, nothing otherwise. */
  update(index: number): MutationRecord[];
  /** The indexes held now, in child order. */
  held(): readonly number[];
}

export interface VirtualRowsOptions {
  /** Rows kept beyond the asked range on each side before they are removed; 0 when absent. */
  margin?: number;
}

/**
 * Keeps the rows of one list: `count()` is the list's row count now, `row(index)` builds row
 * `index` (a `ui-list-item` with that `index`), or answers null for a row it cannot build yet.
 */
export function virtualRows(
  view: RowRecords,
  count: () => number,
  row: (index: number) => ElementNode<"ui-list-item"> | null,
  options: VirtualRowsOptions = {},
): VirtualRows {
  const margin = Math.max(0, Math.floor(options.margin ?? 0));
  let list: WireElement | null = null;
  /** The row index of each child, in child order. */
  const order: number[] = [];
  let last = { from: 0, to: 0 };

  const target = (): WireElement => {
    if (!list) throw new Error("virtualRows: call attach(list) before serving rows");
    return list;
  };

  const removeWhere = (drop: (index: number) => boolean): MutationRecord[] => {
    const out: MutationRecord[] = [];
    // From the last child back, so the positions of those still to remove do not move.
    for (let at = order.length - 1; at >= 0; at -= 1) {
      const index = order[at];
      if (index !== undefined && drop(index)) {
        out.push(view.remove(target(), at));
        order.splice(at, 1);
      }
    }
    return out;
  };

  const insertMissing = (from: number, to: number): MutationRecord[] => {
    const out: MutationRecord[] = [];
    const have = new Set(order);
    for (let i = from; i < to; i += 1) {
      if (have.has(i)) continue;
      const node = row(i);
      if (!node) continue;
      out.push(view.insert(target(), order.length, node));
      order.push(i);
    }
    return out;
  };

  const clamp = (from: number, to: number) => {
    const n = Math.max(0, Math.floor(count()));
    const f = Math.min(Math.max(0, Math.floor(from)), n);
    return { from: f, to: Math.min(Math.max(f, Math.floor(to)), n) };
  };

  return {
    attach(node) {
      list = node;
    },
    range(from, to) {
      last = clamp(from, to);
      const keepFrom = last.from - margin;
      const keepTo = last.to + margin;
      return [...removeWhere((i) => i < keepFrom || i >= keepTo || i >= count()), ...insertMissing(last.from, last.to)];
    },
    refresh() {
      const { from, to } = clamp(last.from, last.to);
      last = { from, to };
      return [...removeWhere(() => true), ...insertMissing(from, to)];
    },
    update(index) {
      const at = order.indexOf(index);
      if (at < 0) return [];
      const out = [view.remove(target(), at)];
      order.splice(at, 1);
      const node = row(index);
      if (node) {
        out.push(view.insert(target(), order.length, node));
        order.push(index);
      }
      return out;
    },
    held: () => order,
  };
}
