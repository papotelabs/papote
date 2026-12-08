// Where the keys move a chart's tooltip (Chart.tsx): along the points, bars or slices, or over a
// heatmap's cells by row and column. A heatmap's rows may differ in length: its index is
// `row * heatWidth + column` (as tipOf and anchorOf read it), and the keys land only on cells that
// exist. Pure functions.

import { heatWidth, type ChartModel } from "./chartModel";

/** How many places the keys can reach: points, bars, slices, or the cells of a heatmap. */
export function stopCount(m: ChartModel): number {
  if (m.kind === "donut") return m.series.length;
  if (m.kind === "heatmap") return m.grid.reduce((sum, r) => sum + r.length, 0);
  return m.points;
}

/**
 * Where `key` moves the tooltip from index `now` (-1: none shown): the index of a place, `null` for
 * Escape (hide it), or `undefined` when the key is not the chart's.
 */
export function keyTarget(m: ChartModel, now: number, key: string): number | null | undefined {
  if (key === "Escape") return null;
  const total = stopCount(m);
  if (total === 0) return undefined;
  if (m.kind === "heatmap") return heatTarget(m.grid, heatWidth(m), now, key);
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      return Math.min(total - 1, now + 1);
    case "ArrowLeft":
    case "ArrowUp":
      return Math.max(0, now - 1);
    case "Home":
      return 0;
    case "End":
      return total - 1;
    default:
      return undefined;
  }
}

/** A heatmap's move: ← → through the cells in reading order, ↑ ↓ to the nearest cell of the next row that has one. */
function heatTarget(grid: readonly (readonly number[])[], cols: number, now: number, key: string): number | undefined {
  const lengthOf = (row: number) => grid[row]?.length ?? 0;
  const first = rowEdge(grid, cols, -1, 1, "start");
  const last = rowEdge(grid, cols, grid.length, -1, "end");
  const row = Math.floor(now / cols);
  const col = now % cols;
  const held = now >= 0 && col < lengthOf(row);
  /** The nearest row past `row` in `step`'s direction that has cells, at `col` or its last cell. */
  const rowStep = (step: 1 | -1): number => {
    for (let r = row + step; r >= 0 && r < grid.length; r += step) {
      const len = lengthOf(r);
      if (len > 0) return r * cols + Math.min(col, len - 1);
    }
    return now;
  };
  switch (key) {
    case "Home":
      return first ?? undefined;
    case "End":
      return last ?? undefined;
    case "ArrowRight":
      if (!held) return first ?? undefined;
      if (col + 1 < lengthOf(row)) return now + 1;
      return rowEdge(grid, cols, row, 1, "start") ?? now;
    case "ArrowLeft":
      if (!held) return first ?? undefined;
      if (col > 0) return now - 1;
      return rowEdge(grid, cols, row, -1, "end") ?? now;
    case "ArrowDown":
      return held ? rowStep(1) : first ?? undefined;
    case "ArrowUp":
      return held ? rowStep(-1) : first ?? undefined;
    default:
      return undefined;
  }
}

/** The first or last cell of the nearest row past `row` in `step`'s direction that has cells, or null. */
function rowEdge(grid: readonly (readonly number[])[], cols: number, row: number, step: 1 | -1, edge: "start" | "end"): number | null {
  for (let r = row + step; r >= 0 && r < grid.length; r += step) {
    const len = grid[r]?.length ?? 0;
    if (len > 0) return r * cols + (edge === "start" ? 0 : len - 1);
  }
  return null;
}
