// Where an overlay goes (a menu, a popover, a tooltip): beside its anchor at the placement
// asked, turned to the other side when it does not fit there, then kept inside the window.
// Pure (rectangles in, a corner out), so it is tested without a page.

import type { Placement } from "@papote/plugin";

export interface Box {
  left: number;
  top: number;
  width: number;
  height: number;
}

/** Room kept between an overlay and the window's edge. */
export const EDGE = 8;

export const PLACEMENTS: readonly Placement[] = ["bottom-start", "bottom-end", "top-start", "top-end", "right-start", "left-start"];

/** A placement prop as a known one, `fallback` for anything else. */
export function placementOf(value: unknown, fallback: Placement = "bottom-start"): Placement {
  return typeof value === "string" && (PLACEMENTS as readonly string[]).includes(value) ? (value as Placement) : fallback;
}

/**
 * The top-left corner of an overlay of `size` against `anchor`, in a window of `view`, `gap`
 * pixels away. Below that does not fit goes above (and the other way), right goes left; then
 * the overlay is moved to stay `EDGE` inside the window where it can.
 */
export function place(anchor: Box, size: { width: number; height: number }, view: { width: number; height: number }, placement: Placement, gap = 4): { left: number; top: number } {
  const [side, align] = placement.split("-") as ["bottom" | "top" | "right" | "left", "start" | "end"];
  const at = side === "bottom" || side === "top" ? placeVertically(anchor, size, view, side, align, gap) : placeHorizontally(anchor, size, view, side, gap);
  return { left: clamp(at.left, size.width, view.width), top: clamp(at.top, size.height, view.height) };
}

/**
 * A tall overlay that never covers its anchor (Popover's `fit`): below it, or above it when it does
 * not fit below and there is more room above; its height capped to the room on that side, the
 * rest scrolled inside it. `align`: the anchor's edge it lines up with; `view.top`: where the room
 * above starts (under the app's top bar).
 */
export function placeBeside(anchor: Box, size: { width: number; height: number }, view: { width: number; height: number; top: number }, align: "start" | "end", gap = 4): { left: number; top: number; maxHeight: number } {
  const below = anchor.top + anchor.height + gap;
  const roomBelow = view.height - EDGE - below;
  const roomAbove = anchor.top - gap - Math.max(EDGE, view.top + gap);
  const down = size.height <= roomBelow || roomBelow >= roomAbove;
  const maxHeight = Math.max(0, down ? roomBelow : roomAbove);
  const left = align === "start" ? anchor.left : anchor.left + anchor.width - size.width;
  return { left: clamp(left, size.width, view.width), top: down ? below : anchor.top - gap - Math.min(size.height, maxHeight), maxHeight };
}

/** `first` when it fits or `second` does not, else `second`. */
const pick = (first: number, second: number, fitsFirst: boolean, fitsSecond: boolean): number => (fitsFirst || !fitsSecond ? first : second);

type Size = { width: number; height: number };

/** Below or above the anchor, aligned to its start or end. */
function placeVertically(anchor: Box, size: Size, view: Size, side: "bottom" | "top", align: "start" | "end", gap: number): { left: number; top: number } {
  const below = anchor.top + anchor.height + gap;
  const above = anchor.top - gap - size.height;
  const fitsBelow = below + size.height <= view.height - EDGE;
  const fitsAbove = above >= EDGE;
  const top = side === "bottom" ? pick(below, above, fitsBelow, fitsAbove) : pick(above, below, fitsAbove, fitsBelow);
  return { left: align === "start" ? anchor.left : anchor.left + anchor.width - size.width, top };
}

/** Right or left of the anchor, level with its top. */
function placeHorizontally(anchor: Box, size: Size, view: Size, side: "right" | "left", gap: number): { left: number; top: number } {
  const right = anchor.left + anchor.width + gap;
  const leftSide = anchor.left - gap - size.width;
  const fitsRight = right + size.width <= view.width - EDGE;
  const fitsLeft = leftSide >= EDGE;
  const left = side === "right" ? pick(right, leftSide, fitsRight, fitsLeft) : pick(leftSide, right, fitsLeft, fitsRight);
  return { left, top: anchor.top };
}

/** `at` kept so `size` stays inside `0..room`, the start winning when it cannot. */
function clamp(at: number, size: number, room: number): number {
  const last = room - EDGE - size;
  return Math.max(EDGE, Math.min(Number.isNaN(at) ? EDGE : at, Number.isNaN(last) ? EDGE : last));
}
