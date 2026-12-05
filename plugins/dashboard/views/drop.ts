// What a drop on the editable grid does to the layout (wiki: Dashboard plugin › Dragging: a shell
// widget). The shell's grid sends one `move { key, column, row }` or `resize { key, columns, rows }`
// at the drop; these read it as untrusted, run the ported placing functions and answer the new
// layout, or `null` when there is nothing to save: a payload that is not one, a panel not on the
// dashboard, or a drop that changes nothing.

import { COLUMNS, MAX_ROWS, placePanel, resizePanel, type Box, type Height, type Placed } from "../shared/layout.ts";

/** The latest row a panel may start on: the grid's own (`MAX_GRID_ROW` of `@papote/plugin`). */
const LAST_ROW = 1000;

export interface MoveDrop {
  key: string;
  column: number;
  row: number;
}

export interface ResizeDrop {
  key: string;
  columns: number;
  rows: Height;
}

function record(p: unknown): Record<string, unknown> | null {
  return typeof p === "object" && p !== null && !Array.isArray(p) ? (p as Record<string, unknown>) : null;
}

function whole(v: unknown, min: number, max: number): number | null {
  return typeof v === "number" && Number.isFinite(v) ? Math.max(min, Math.min(max, Math.round(v))) : null;
}

/** A `move` payload, its column within the grid and its row from 1; `null` when it is not one. */
export function readMove(p: unknown): MoveDrop | null {
  const r = record(p);
  if (!r || typeof r.key !== "string") return null;
  const column = whole(r.column, 1, COLUMNS);
  const row = whole(r.row, 1, LAST_ROW);
  return column === null || row === null ? null : { key: r.key, column, row };
}

/** A `resize` payload, its width 1 to 4 and its height `"fit"` or 1 to 8; `null` when it is not one. */
export function readResize(p: unknown): ResizeDrop | null {
  const r = record(p);
  if (!r || typeof r.key !== "string") return null;
  const columns = whole(r.columns, 1, COLUMNS);
  const rows = r.rows === "fit" ? "fit" : whole(r.rows, 1, MAX_ROWS);
  return columns === null || rows === null ? null : { key: r.key, columns, rows };
}

/** Whether two layouts put every panel at the same place and size. */
export function sameLayout(a: readonly Placed<Box>[], b: readonly Placed<Box>[]): boolean {
  const shape = (ps: readonly Placed<Box>[]) =>
    ps
      .map((p) => `${p.id}@${p.row},${p.column}:${p.width}x${p.height}`)
      .sort((x, y) => x.localeCompare(y))
      .join(";");
  return shape(a) === shape(b);
}

/** The layout after the panel `key` was dropped with its top-left on the cell given; its width kept. */
export function moved<T extends Box>(panels: readonly Placed<T>[], drop: MoveDrop): Placed<T>[] | null {
  const panel = panels.find((p) => p.id === drop.key);
  if (!panel) return null;
  const next = placePanel(panels, panel, { row: drop.row, column: drop.column, columns: null });
  return sameLayout(panels, next) ? null : next;
}

/** The layout after the panel `key` was resized where it stands. */
export function resized<T extends Box>(panels: readonly Placed<T>[], drop: ResizeDrop): Placed<T>[] | null {
  if (!panels.some((p) => p.id === drop.key)) return null;
  const next = resizePanel(panels, drop.key, { width: drop.columns, height: drop.rows });
  return sameLayout(panels, next) ? null : next;
}
