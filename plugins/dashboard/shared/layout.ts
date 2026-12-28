// The placing functions of a dashboard's grid (wiki:
// Dashboard plugin › Layout): the panel being placed stays where it is put, every other goes down
// until it is clear; a panel is kept inside the grid; empty cells are merged into runs, joined
// across rows when they line up, with one full row after the last. The backend has the same
// functions in Rust (backend/src/layout.rs); shared/layout-cases.json tests both.
//
// A panel is named by its `id`.

/** The grid's columns; a panel's width is some of them. */
export const COLUMNS = 4;
/** The most rows a panel can span. */
export const MAX_ROWS = 8;
/** The last row a panel may start on: the file's reader refuses one past it (`MAX_ROW` in the backend). */
export const MAX_ROW = 1000;

/**
 * Thrown by `placePanel`, `resizePanel` and `movePanel` when a panel would have to start below
 * `MAX_ROW`: the change is refused and nothing moves, as the backend's `layout.rs` refuses it.
 */
export class NoRoom extends Error {
  constructor() {
    super(`There is no room: a panel would go below row ${MAX_ROW}.`);
    this.name = "NoRoom";
  }
}

export type Height = "fit" | number;

/** What the placing functions need of a panel. */
export interface Box {
  id: string;
  width: number;
  height: Height;
  column?: number;
  row?: number;
}

/** A panel with its place: the column and row it starts on, from 1. */
export type Placed<T extends Box> = T & { column: number; row: number };

/** A run of cells no panel takes, from 1. */
export interface EmptySlot {
  row: number;
  rows: number;
  column: number;
  columns: number;
}

export function rowsOf(panel: Pick<Box, "height">): number {
  return panel.height === "fit" ? 1 : panel.height;
}

function readingOrder(a: Placed<Box>, b: Placed<Box>): number {
  return a.row - b.row || a.column - b.column;
}

/** Which cells of the grid are taken, by row then column, both from 1. */
class Cells {
  private readonly taken: boolean[][] = [];

  /** The last row a panel reaches; 0 for none. */
  get rows(): number {
    return Math.max(0, this.taken.length - 1);
  }

  isFree(row: number, column: number): boolean {
    return this.taken[row]?.[column] !== true;
  }

  fits(panel: Pick<Box, "width" | "height">, row: number, column: number): boolean {
    for (let down = 0; down < rowsOf(panel); down += 1) {
      for (let across = 0; across < panel.width; across += 1) {
        if (!this.isFree(row + down, column + across)) return false;
      }
    }
    return true;
  }

  take(panel: Placed<Box>): void {
    for (let down = 0; down < rowsOf(panel); down += 1) {
      const cells = (this.taken[panel.row + down] ??= []);
      for (let across = 0; across < panel.width; across += 1) cells[panel.column + across] = true;
    }
  }
}

/** The column nearest `column` a panel of `width` can start on and still end within the grid. */
function withinGrid(column: number, width: number): number {
  return Math.max(1, Math.min(column, COLUMNS - width + 1));
}

/**
 * Every panel with its place, in reading order. Panels without a place follow one another, each on
 * the first cells free after the one before (CSS's sparse `grid-auto-flow: row`).
 */
export function placed<T extends Box>(panels: readonly T[]): Placed<T>[] {
  const cells = new Cells();
  const out: Placed<T>[] = [];
  const unplaced: T[] = [];
  for (const panel of panels) {
    if (panel.column === undefined || panel.row === undefined) {
      unplaced.push(panel);
    } else {
      const kept = { ...panel, column: panel.column, row: panel.row };
      cells.take(kept);
      out.push(kept);
    }
  }
  let row = 1;
  let column = 1;
  for (const panel of unplaced) {
    while (column + panel.width - 1 > COLUMNS || !cells.fits(panel, row, column)) {
      // The next column would leave the panel past the grid's edge: start the next row instead.
      if (column + panel.width > COLUMNS) {
        row += 1;
        column = 1;
      } else {
        column += 1;
      }
    }
    const put = { ...panel, column, row };
    cells.take(put);
    out.push(put);
    column += panel.width;
  }
  return out.toSorted(readingOrder);
}

/**
 * No two panels on one cell: the panel `fixed` stays where it was put, and every other, in reading
 * order, goes down until it is clear of those already placed. Throws `NoRoom` when one would start
 * below `MAX_ROW`.
 */
function settle<T extends Box>(panels: readonly Placed<T>[], fixed: string): Placed<T>[] {
  const first = panels.filter((p) => p.id === fixed);
  const rest = panels.filter((p) => p.id !== fixed).sort(readingOrder);
  const cells = new Cells();
  const settled = [...first, ...rest].map((panel) => {
    const column = withinGrid(panel.column, panel.width);
    let row = panel.row;
    while (!cells.fits(panel, row, column)) row += 1;
    if (row > MAX_ROW) throw new NoRoom();
    const put = { ...panel, column, row };
    cells.take(put);
    return put;
  });
  return settled.toSorted(readingOrder);
}

/**
 * The width a panel gets on a slot `columns` wide: its own, as wide as the slot at most. `null`
 * (the one column of a narrow page): its own.
 */
export function widthInSlot(width: number, columns: number | null): number {
  return Math.max(1, Math.min(width, columns ?? width, COLUMNS));
}

/** Puts `panel` with its top-left on `at`, as wide as `at.columns` at most; the panels in its way move down. Throws `NoRoom` past `MAX_ROW`. */
export function placePanel<T extends Box>(
  panels: readonly Placed<T>[],
  panel: T,
  at: { row: number; column: number; columns: number | null },
): Placed<T>[] {
  const put = { ...panel, width: widthInSlot(panel.width, at.columns), column: at.column, row: at.row };
  return settle([...panels.filter((p) => p.id !== panel.id), put], panel.id);
}

export function removePanel<T extends Box>(panels: readonly Placed<T>[], id: string): Placed<T>[] {
  return panels.filter((p) => p.id !== id);
}

/** Changes a panel's size where it stands; the panels it now reaches move down. Throws `NoRoom` past `MAX_ROW`. */
export function resizePanel<T extends Box>(
  panels: readonly Placed<T>[],
  id: string,
  size: { width?: number; height?: Height },
): Placed<T>[] {
  return settle(
    panels.map((p) => (p.id === id ? { ...p, ...size } : p)),
    id,
  );
}

/** Swaps the panel's place with the one before (`-1`) or after (`1`) it; a panel at an end stays. */
export function movePanel<T extends Box>(panels: readonly Placed<T>[], id: string, step: -1 | 1): readonly Placed<T>[] {
  const index = panels.findIndex((p) => p.id === id);
  const panel = panels[index];
  const other = panels[index + step];
  if (panel === undefined || other === undefined) return panels;
  return settle(
    panels.map((each) => {
      if (each === panel) return { ...panel, column: other.column, row: other.row };
      if (each === other) return { ...other, column: panel.column, row: panel.row };
      return each;
    }),
    id,
  );
}

/** A panel's place in the reading order, from 1; 0 when it is not there. */
export function placeOf(panels: readonly Placed<Box>[], id: string): number {
  return panels.findIndex((p) => p.id === id) + 1;
}

function freeRuns(cells: Cells, row: number): { column: number; columns: number }[] {
  const runs: { column: number; columns: number }[] = [];
  let column = 1;
  while (column <= COLUMNS) {
    if (!cells.isFree(row, column)) {
      column += 1;
      continue;
    }
    const first = column;
    while (column <= COLUMNS && cells.isFree(row, column)) column += 1;
    runs.push({ column: first, columns: column - first });
  }
  return runs;
}

/**
 * The cells the panels leave empty, merged into runs: those of each row, joined across rows when
 * they line up, then always a whole row after the last (the grid's last slot: where **Add a panel**
 * is found, whatever the rows above hold). On a narrow page only that row after them.
 */
export function emptySlots(panels: readonly Placed<Box>[], narrow: boolean): EmptySlot[] {
  const cells = new Cells();
  for (const p of panels) cells.take(p);
  const after = { row: cells.rows + 1, rows: 1, column: 1, columns: COLUMNS };
  if (narrow) return [after];
  const slots: EmptySlot[] = [];
  for (let row = 1; row <= cells.rows; row += 1) {
    for (const run of freeRuns(cells, row)) {
      const above = slots.find((s) => s.row + s.rows === row && s.column === run.column && s.columns === run.columns);
      if (above === undefined) slots.push({ row, rows: 1, ...run });
      else above.rows += 1;
    }
  }
  slots.push(after);
  return slots;
}

/** The first empty slot a panel of `width` fits in: where a tool or a command puts a new panel. */
export function firstSlotFor(panels: readonly Placed<Box>[], width: number): EmptySlot {
  const fits = emptySlots(panels, false).find((s) => s.columns >= width);
  const last = panels.reduce((most, p) => Math.max(most, p.row + rowsOf(p) - 1), 0);
  return fits ?? { row: last + 1, rows: 1, column: 1, columns: COLUMNS };
}
