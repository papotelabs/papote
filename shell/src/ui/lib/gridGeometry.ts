// The arithmetic of an editable grid's gestures (wiki: Dashboard plugin, "Dragging: a shell
// widget"): which cell a point is over, where a moved or resized cell would go, and whether it
// fits. Pure: the gesture code (gridEdit.ts) measures the grid and feeds it numbers.

/** A cell's place and size, in grid lines from 1; `fit`: one row, as tall as its content. */
export interface Spot {
  column: number;
  row: number;
  columns: number;
  rows: number;
  fit?: true;
}

/** What the gesture code measured of the grid: its tracks and gaps, in CSS pixels. */
export interface GridMetrics {
  columns: number[];
  rows: number[];
  columnGap: number;
  rowGap: number;
  /** The height of a row past the last drawn one. */
  rowUnit: number;
}

/** The latest row a cell may start on (the contract's `MAX_GRID_ROW`). */
export const LAST_ROW = 1000;

/** A resolved `grid-template-columns` or `-rows` (`"96px 120.5px"`) as numbers; other words are left out. */
export function tracksOf(value: string): number[] {
  const out: number[] = [];
  for (const word of value.trim().split(/\s+/)) {
    const m = /^(-?\d+(?:\.\d+)?)px$/.exec(word);
    if (m) out.push(Number(m[1]));
  }
  return out;
}

/**
 * The grid line (from 1) of the track `offset` pixels from the grid's start falls in; a point in
 * a gap belongs to the nearer track. Before the first track: 0. Past the last: tracks of `unit`
 * go on (rows below the last drawn one).
 */
export function lineAt(offset: number, tracks: readonly number[], gap: number, unit: number): number {
  if (offset < 0) return 0;
  let start = 0;
  for (let i = 0; i < tracks.length; i += 1) {
    const size = tracks[i] ?? 0;
    if (offset < start + size + gap / 2) return i + 1;
    start += size + gap;
  }
  const step = Math.max(1, unit + gap);
  return tracks.length + 1 + Math.floor(Math.max(0, offset - start + gap / 2) / step);
}

/** The cell (column, row) under a point given from the grid's start corner. */
export function cellAt(m: GridMetrics, x: number, y: number): { column: number; row: number } {
  const lastColumn = m.columns.at(-1) ?? 0;
  return { column: lineAt(x, m.columns, m.columnGap, lastColumn), row: lineAt(y, m.rows, m.rowGap, m.rowUnit) };
}

/** Whether `spot` lies inside a grid of `columns` and keeps to `maxRows` rows high. */
export function fits(spot: Spot, columns: number, maxRows: number): boolean {
  return spot.column >= 1 && spot.row >= 1 && spot.row <= LAST_ROW && spot.columns >= 1 && spot.column + spot.columns - 1 <= columns && spot.rows >= 1 && spot.rows <= maxRows;
}

/** Where `origin` goes when the cell under the pointer is `at`, grabbed `grab` cells from its corner. */
export function movedTo(origin: Spot, at: { column: number; row: number }, grab: { column: number; row: number }): Spot {
  return { ...origin, column: at.column - grab.column, row: at.row - grab.row };
}

/**
 * What `origin` becomes when its far corner is dragged over the cell `at`: at least one column and
 * one row. A fitting cell that keeps one row stays fitting.
 */
export function resizedTo(origin: Spot, at: { column: number; row: number }): Spot {
  const columns = Math.max(1, at.column - origin.column + 1);
  const rows = Math.max(1, at.row - origin.row + 1);
  return withSize(origin, columns, rows);
}

function withSize(origin: Spot, columns: number, rows: number): Spot {
  const spot: Spot = { column: origin.column, row: origin.row, columns, rows };
  if (origin.fit && rows === 1) spot.fit = true;
  return spot;
}

/** Where the grab point sits in `origin`: the cell under the pointer, kept inside the spot. */
export function grabOf(origin: Spot, at: { column: number; row: number }): { column: number; row: number } {
  const clamp = (n: number, max: number) => Math.min(Math.max(0, n), max);
  return { column: clamp(at.column - origin.column, origin.columns - 1), row: clamp(at.row - origin.row, origin.rows - 1) };
}

/** One arrow press while moving: one cell, kept inside the grid (the keyboard never leaves it). */
export function stepMove(spot: Spot, dColumn: number, dRow: number, columns: number): Spot {
  const lastStart = Math.max(1, columns - spot.columns + 1);
  return { ...spot, column: Math.min(lastStart, Math.max(1, spot.column + dColumn)), row: Math.min(LAST_ROW, Math.max(1, spot.row + dRow)) };
}

/** One arrow press while resizing: a column or a row, kept within the grid and `maxRows`. */
export function stepResize(spot: Spot, dColumns: number, dRows: number, columns: number, maxRows: number, origin: Spot): Spot {
  const room = Math.max(1, columns - spot.column + 1);
  const next = withSize(origin, Math.min(room, Math.max(1, spot.columns + dColumns)), Math.min(maxRows, Math.max(1, spot.rows + dRows)));
  return next;
}

/** Whether a drop of `spot` changes `origin`. */
export function changed(origin: Spot, spot: Spot): boolean {
  return origin.column !== spot.column || origin.row !== spot.row || origin.columns !== spot.columns || origin.rows !== spot.rows || origin.fit !== spot.fit;
}

/** Where the outline is drawn: `spot` cut to the grid, so a refused one still shows inside it. */
export function drawnSpot(spot: Spot, columns: number, maxRows: number): Spot {
  const column = Math.min(columns, Math.max(1, spot.column));
  const row = Math.min(LAST_ROW, Math.max(1, spot.row));
  return { column, row, columns: Math.min(columns - column + 1, Math.max(1, spot.columns - (column - spot.column))), rows: Math.min(maxRows, Math.max(1, spot.rows)) };
}
