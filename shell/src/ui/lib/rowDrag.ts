// Moving a list's rows with the pointer (mouse or pen; a finger scrolls): a press that travels a
// few pixels starts a drag. A copy of the row follows the pointer and a line shows where the rows
// would go (dragGhost.ts), beside the row under the pointer, on the half it is over; the release
// calls `drop` with the target listOrder.ts computes. Escape cancels. Pointer events rather than
// HTML drag and drop: the desktop app's webview takes native drags for files. SelectList, the
// header's tab strip and `ui-tabs` use it, the strips sideways (`axis: "x"`).

import { onCleanup } from "solid-js";
import { startDragGhost, type DragGhost } from "./dragGhost";
import type { DropSide, ReorderTarget } from "./listOrder";
import { inControl } from "./native";

/** Pixels the pointer travels before a press becomes a drag (a click stays a click). */
const DRAG_START_PX = 4;
/** How far a list scrolls in one move for a pointer at `at` between its `first` and `last` edges: toward an edge it is near. */
function edgeScroll(at: number, first: number, last: number): number {
  if (at < first + EDGE_PX) return -EDGE_STEP_PX;
  return at > last - EDGE_PX ? EDGE_STEP_PX : 0;
}

/** Which side of a row's middle the pointer is on: the dropped row goes before it or after it. */
function sideOf(at: number, middle: number): DropSide {
  return at < middle ? "before" : "after";
}

/** Within this many pixels of the list's start or end, a drag scrolls it. */
const EDGE_PX = 24;
const EDGE_STEP_PX = 12;

export interface RowDragOptions {
  /** Whether rows may move now (a reorder handler, no sort in force). */
  enabled: () => boolean;
  /** The keys a drag that starts on `key` moves, in list order. */
  moving: (key: string) => string[];
  target: (keys: readonly string[], over: string, side: DropSide) => ReorderTarget | null;
  drop: (keys: string[], to: ReorderTarget) => void;
  /** The list's direction: `y` (the default) down, `x` sideways (inline start to end, left to right). */
  axis?: "x" | "y";
  /** What a row is, each with its key in `data-key`; `[role="option"]` by default. */
  item?: string;
  /** Whether a press may start a drag; by default not on a control inside the row. */
  pressable?: (e: PointerEvent) => boolean;
}

interface Press {
  key: string;
  row: HTMLElement;
  x: number;
  y: number;
  pointer: number;
}

export function createRowDrag(opts: RowDragOptions) {
  const item = opts.item ?? '[role="option"]';
  const across = opts.axis === "x";
  const pressable = opts.pressable ?? ((e: PointerEvent) => !inControl(e));
  let press: Press | null = null;
  let keys: string[] = [];
  let to: ReorderTarget | null = null;
  let ghost: DragGhost | null = null;
  /** The click that ends a drag is not a click on a row. */
  let swallowClick = false;

  const rowsOf = (list: HTMLElement) => [...list.querySelectorAll<HTMLElement>(item)];
  const rowUnder = (x: number, y: number, list: HTMLElement): HTMLElement | null => {
    const row = document.elementFromPoint(x, y)?.closest<HTMLElement>(item);
    return row && list.contains(row) ? row : null;
  };

  const reset = () => {
    press = null;
    keys = [];
    to = null;
    ghost?.remove();
    ghost = null;
    window.removeEventListener("keydown", onEscape, true);
  };
  /** Escape, wherever the focus is: the drag ends, and its release is no click. */
  function onEscape(e: KeyboardEvent) {
    if (e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    reset();
    swallowClick = true;
  }
  onCleanup(reset);

  const start = (list: HTMLElement, p: Press, pointer: number) => {
    keys = opts.moving(p.key);
    const moving = new Set(keys);
    const rows = rowsOf(list).filter((r) => r.dataset.key !== undefined && moving.has(r.dataset.key));
    ghost = startDragGhost(list, p.row, rows, keys.length, () => rowsOf(list), across);
    window.addEventListener("keydown", onEscape, true);
    list.setPointerCapture(pointer);
  };

  const onPointerDown = (e: PointerEvent) => {
    swallowClick = false;
    if (!opts.enabled() || e.button !== 0 || e.pointerType === "touch" || !pressable(e)) return;
    const row = e.target instanceof Element ? e.target.closest<HTMLElement>(item) : null;
    const key = row?.dataset.key;
    if (row && key !== undefined) press = { key, row, x: e.clientX, y: e.clientY, pointer: e.pointerId };
  };

  const onPointerMove = (e: PointerEvent & { currentTarget: HTMLElement }) => {
    if (press?.pointer !== e.pointerId) return;
    const list = e.currentTarget;
    if (!ghost) {
      if (Math.hypot(e.clientX - press.x, e.clientY - press.y) < DRAG_START_PX) return;
      start(list, press, e.pointerId);
    }
    ghost?.follow(e.clientX - press.x, e.clientY - press.y);
    const box = list.getBoundingClientRect();
    const at = across ? e.clientX : e.clientY;
    const [first, last] = across ? [box.left, box.right] : [box.top, box.bottom];
    const scroll = edgeScroll(at, first, last);
    if (across) list.scrollLeft += scroll;
    else list.scrollTop += scroll;
    // Sideways, the pointer may wander off the strip's height: its row is read on the strip's middle.
    const row = rowUnder(e.clientX, across ? box.top + box.height / 2 : e.clientY, list);
    const key = row?.dataset.key;
    if (!row || key === undefined) return;
    const r = row.getBoundingClientRect();
    const side = sideOf(at, across ? r.left + r.width / 2 : r.top + r.height / 2);
    to = opts.target(keys, key, side);
    ghost?.line(to ? row : null, side);
  };

  const onPointerUp = (e: PointerEvent) => {
    if (press?.pointer !== e.pointerId) return;
    const dragged = ghost !== null;
    const done = dragged ? to : null;
    const moved = keys;
    reset();
    swallowClick = dragged;
    if (done) opts.drop(moved, done);
  };

  return {
    handlers: { onPointerDown, onPointerMove, onPointerUp, onPointerCancel: reset, onLostPointerCapture: onPointerUp },
    /** True once for the click a drag's release (or its Escape) makes. */
    takeClick: () => {
      const was = swallowClick;
      swallowClick = false;
      return was;
    },
  };
}
