// What a row drag (rowDrag.ts) draws, the same for every list and strip: the dragged rows dimmed in
// place, a copy of the grabbed row that follows the pointer along the list's axis (a count on it
// when several rows move), and an accent line in the gap where they would land. Plain DOM in the
// list's layer (the page, or the open modal dialog holding it), `pointer-events: none`, so what is
// under the pointer is still the list's.

import type { DropSide } from "./listOrder";
import { cx } from "./native";
import { layerFor } from "./overlay";

const GHOST = "ui-drag-ghost pointer-events-none fixed z-70 overflow-hidden rounded-md border border-accent-line bg-surface opacity-90 shadow-pop";
/** Several rows: a second card peeks out behind the copy. */
const STACKED = "shadow-[4px_4px_0_-1px_var(--color-surface),4px_4px_0_0_var(--color-border)]";
const COUNT = "absolute inset-bs-1 end-1 min-inline-[1.25rem] rounded-full bg-accent px-1 text-center text-xs leading-5 font-semibold text-on-accent";
const LINE = cx(
  "ui-drop-line pointer-events-none fixed z-70 rounded-full bg-accent",
  "transition-transform duration-75 motion-reduce:transition-none",
);
/** The line's thickness, in pixels. */
const LINE_PX = 2;
const DIMMED = "0.4";

export interface DragGhost {
  /** The pointer moved by (dx, dy) since the press. */
  follow: (dx: number, dy: number) => void;
  /** The line beside `row`, on `side`; none for null. */
  line: (row: HTMLElement | null, side: DropSide) => void;
  remove: () => void;
}

/** The edge of `box` on `side` (the left or top one for "before"), along the strip's direction. */
function edgeOf(box: DOMRect, side: DropSide, across: boolean): number {
  if (across) return side === "before" ? box.left : box.right;
  return side === "before" ? box.top : box.bottom;
}

/** Where a gap is: halfway between `row`'s edge on `side` and its neighbour's facing edge. */
export function gapAt(row: HTMLElement, side: DropSide, rows: readonly HTMLElement[], across: boolean): number {
  const r = row.getBoundingClientRect();
  const edge = edgeOf(r, side, across);
  const next = rows[rows.indexOf(row) + (side === "before" ? -1 : 1)]?.getBoundingClientRect();
  if (!next) return edge;
  const facing = edgeOf(next, side === "before" ? "after" : "before", across);
  // A neighbour on another line (a wrapped strip, another group's label between) does not count.
  const apart = side === "before" ? edge - facing : facing - edge;
  const near = apart >= 0 && apart < r[across ? "width" : "height"];
  return near ? (edge + facing) / 2 : edge;
}

/**
 * Starts the drawing of a drag of `moving` (rows of `list`, the grabbed one `grabbed`), `count`
 * rows in all; `rows` gives the list's rows in order, for the gaps between them.
 */
export function startDragGhost(
  list: HTMLElement,
  grabbed: HTMLElement,
  moving: readonly HTMLElement[],
  count: number,
  rows: () => HTMLElement[],
  across: boolean,
): DragGhost {
  const layer = layerFor(list);
  const from = grabbed.getBoundingClientRect();
  const looks = getComputedStyle(grabbed);

  const ghost = document.createElement("div");
  ghost.className = cx(GHOST, count > 1 && STACKED);
  ghost.setAttribute("aria-hidden", "true");
  Object.assign(ghost.style, {
    left: `${String(from.left)}px`,
    top: `${String(from.top)}px`,
    width: `${String(from.width)}px`,
    height: `${String(from.height)}px`,
    font: looks.font,
    color: looks.color,
  });
  const copy = grabbed.cloneNode(true);
  if (copy instanceof HTMLElement) {
    copy.removeAttribute("id");
    for (const el of copy.querySelectorAll("[id]")) el.removeAttribute("id");
    Object.assign(copy.style, { margin: "0", width: "100%", height: "100%", opacity: "1", boxShadow: "none" });
    copy.inert = true;
    ghost.append(copy);
  }
  if (count > 1) {
    const badge = document.createElement("span");
    badge.className = COUNT;
    badge.textContent = String(count);
    ghost.append(badge);
  }

  const line = document.createElement("div");
  line.className = LINE;
  line.setAttribute("aria-hidden", "true");
  line.hidden = true;
  layer.appendChild(ghost);
  layer.appendChild(line);

  const dimmed = moving.map((row) => [row, row.style.opacity] as const);
  for (const [row] of dimmed) row.style.opacity = DIMMED;

  return {
    follow: (dx, dy) => {
      // Along the list only, kept within its box.
      const box = list.getBoundingClientRect();
      const shift = across
        ? Math.min(Math.max(dx, box.left - from.left), box.right - from.right)
        : Math.min(Math.max(dy, box.top - from.top), box.bottom - from.bottom);
      ghost.style.transform = across ? `translateX(${String(shift)}px)` : `translateY(${String(shift)}px)`;
    },
    line: (row, side) => {
      line.hidden = row === null;
      if (row === null) return;
      const r = row.getBoundingClientRect();
      const at = gapAt(row, side, rows(), across) - LINE_PX / 2;
      Object.assign(line.style, across
        ? { left: "0px", top: `${String(r.top)}px`, width: `${String(LINE_PX)}px`, height: `${String(r.height)}px`, transform: `translateX(${String(at)}px)` }
        : { left: `${String(r.left)}px`, top: "0px", width: `${String(r.width)}px`, height: `${String(LINE_PX)}px`, transform: `translateY(${String(at)}px)` });
    },
    remove: () => {
      ghost.remove();
      line.remove();
      for (const [row, was] of dimmed) row.style.opacity = was;
    },
  };
}
