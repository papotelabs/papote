// Where one row of a `reorderable` table or virtual list goes, as plain functions (the drag is
// rowDrag.ts's, the table's targets listOrder.ts's). The view owns the order: the shell sends the
// move and draws nothing moved; once the view's rows come back in an order where the row stands at
// its new place, the move is settled and the shell says so and focuses the row. No DOM here, so it
// is tested alone (test/rowMove.test.ts).

import type { DropSide, ReorderTarget } from "./listOrder";

/** A table row's move as sent: `from` and `to` its indexes among the rows that move, before and once moved. */
export interface RowMove {
  key: string;
  from: number;
  to: number;
  before: string | null;
}

/** `key` (one of `order`) taken to `to` (listOrder's target over `order`); null when it is not there. */
export function rowMoveOf(order: readonly string[], key: string, to: ReorderTarget): RowMove | null {
  const from = order.indexOf(key);
  if (from < 0) return null;
  return { key, from, to: to.index, before: to.before };
}

/**
 * In a list of `count` rows, where row `from` dropped on the `side` half of row `over` lands: its
 * index once moved; null when it would stay where it is.
 */
export function dropIndex(from: number, over: number, side: DropSide, count: number): number | null {
  if (from === over || from < 0 || over < 0 || from >= count || over >= count) return null;
  const slot = side === "before" ? over : over + 1;
  const to = slot > from ? slot - 1 : slot;
  return to === from ? null : to;
}

/** Alt+↑ (`-1`) or Alt+↓ (`1`) on row `from` of `count`: its index once moved; null at an end. */
export function stepIndex(from: number, step: -1 | 1, count: number): number | null {
  const to = from + step;
  return from < 0 || to < 0 || to >= count ? null : to;
}

/** A move sent and not drawn yet: the row's key and the index it should land at. */
export interface PendingRowMove {
  key: string;
  to: number;
}

/** Whether the view has drawn `pending`'s row at its new index (`indexOf` reads where it stands now). */
export function rowMoveSettled(pending: PendingRowMove, indexOf: (key: string) => number | undefined): boolean {
  return indexOf(pending.key) === pending.to;
}
