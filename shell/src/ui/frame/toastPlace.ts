// Where the toast stack stands from regular width, as pure arithmetic on the boxes measured by
// toastAnchor.ts: the corner the person chose (Settings › Notifications › Advanced, `toastPosition`)
// on the window's physical side, left or right, whatever the writing direction.
//
// On the side the right panes stand (the pane bar, and the head of the pane shown), the stack keeps
// inside that pane's edge and clear of the bar, and at a top corner hangs under the head; on the
// other side it keeps clear of the navigation standing on that edge (Settings' list, a tab's rail
// of panes), and at a top corner hangs under the top bar and any strip. A pane on the other side
// only narrows the room. Its bottom edge (toastFloor.ts) clears the composers under it alone.

import type { ToastPosition } from "../../state/notificationPrefs";

/** The space between the head's bottom (or the bars') and the stack. */
export const TOP_GAP = 8;
/** The space between the stack's side and what it keeps clear of (or the window's edge), and at its other side. */
export const END_GAP = 12;

export interface Edges {
  readonly top: number;
  readonly bottom: number;
  readonly left: number;
  readonly right: number;
}

export type Side = "left" | "right";

/** The physical side of a corner. */
export function sideOf(position: ToastPosition): Side {
  return position.endsWith("left") ? "left" : "right";
}

/** Whether a corner is at the window's bottom. */
export function atBottom(position: ToastPosition): boolean {
  return position.startsWith("bottom");
}

/** In CSS px: the stack's top limit (where a top corner's stack starts), its distance from its side, the width it may take. */
export interface ToastPlace {
  top: number;
  x: number;
  room: number;
}

export interface PlaceInput {
  side: Side;
  /** The shown pane's head; null: no pane is shown. */
  head: Edges | null;
  /** The bars above the page that are shown. */
  bars: readonly Edges[];
  /** The pane bar, when shown. */
  rail: Edges | null;
  /** The navigation columns standing on the page's edges. */
  navs: readonly Edges[];
  /** The window's width. */
  width: number;
}

/** Which half of the window a box stands in. */
function sideOfBox(b: Edges, width: number): Side {
  return b.left + b.right < width ? "left" : "right";
}

/** How far a box reaches in from `side`'s edge of the window. */
function reach(b: Edges, side: Side, width: number): number {
  return side === "left" ? b.right : width - b.left;
}

/**
 * Where the stack goes on `side`: under the head and inside its pane's outer edge when the pane
 * stands on that side, else under the bars and clear of that side's navigation; null when neither
 * a head on that side nor a bar is on the page (the stack keeps its own defaults). The pane's
 * width, not its place, sets the room, so a pane still sliding in does not squeeze the toasts.
 */
export function placeOf(o: PlaceInput): ToastPlace | null {
  const here = (b: Edges | null): b is Edges => b !== null && sideOfBox(b, o.width) === o.side;
  const head = here(o.head) ? o.head : null;
  const rail = here(o.rail) ? reach(o.rail, o.side, o.width) : 0;
  // A navigation laid as a row above the page (a narrow page's) stands on no side.
  const navs = o.navs.filter((n) => here(n) && n.bottom - n.top > n.right - n.left).map((n) => reach(n, o.side, o.width));
  if (head !== null) {
    const outer = o.side === "left" ? head.left : o.width - head.right;
    const x = Math.max(outer, rail) + END_GAP;
    return { top: head.bottom + TOP_GAP, x, room: Math.max(0, head.right - head.left - 2 * END_GAP) };
  }
  if (o.bars.length === 0) return null;
  const x = Math.max(rail, ...navs) + END_GAP;
  const other: Side = o.side === "left" ? "right" : "left";
  const across = [o.head, o.rail].filter((b): b is Edges => b !== null && sideOfBox(b, o.width) === other).map((b) => reach(b, other, o.width));
  return { top: Math.max(...o.bars.map((b) => b.bottom)) + TOP_GAP, x, room: Math.max(0, o.width - x - END_GAP - Math.max(0, ...across)) };
}

/** The space left between a composer's top and the stack. */
const FLOOR_GAP = 8;

/**
 * How far from the window's bottom the stack must end to clear the composers under it: the boxes
 * shown that overlap the stack's span across; 0 when none does.
 */
export function floorOf(boxes: readonly Edges[], windowHeight: number, span: { left: number; right: number }): number {
  let floor = 0;
  for (const b of boxes) {
    if (b.bottom - b.top > 0 && b.left < span.right && b.right > span.left) floor = Math.max(floor, windowHeight - b.top + FLOOR_GAP);
  }
  return floor;
}
