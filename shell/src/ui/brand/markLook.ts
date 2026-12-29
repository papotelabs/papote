// The turn mark's classes (TurnMark.tsx), by part: the keyframes are tailwind.css's mark-* ones, the
// colours base.css's --mark-ink (muted plum, lilac-cream on dark) and --mark-live (tangerine).

/** A wait (thinking, a tool running), writing, a finished turn, a failed one, a turn held for a free place. */
export type MarkState = "wait" | "writing" | "done" | "error" | "held";

export const MARK = "inline-flex flex-none align-middle";
export const MARK_SVG = "block overflow-visible";

/** The bubble at rest: the ring, and its tail filled. */
export const MARK_RING = "fill-none stroke-(--mark-ink) [stroke-width:3]";
export const MARK_TAIL = "fill-(--mark-ink) stroke-(--mark-ink) [stroke-width:1.2] [stroke-linejoin:round]";

/** A wait is one path, tail and ring: a solid pale track (--mark-ink mixed into the ground the mark sits on,
 *  --mark-ground, the surface unless a parent says otherwise; no opacity, so nothing doubles where the tail
 *  meets the ring), and the tangerine arc drawing itself over it; still, the tail and the start of the ring. */
export const MARK_WAIT = "fill-none [stroke-width:3] [stroke-linejoin:round]";
export const MARK_TRACK = "stroke-[color-mix(in_srgb,var(--mark-ink)_24%,var(--mark-ground,var(--surface)))]";
export const MARK_ARC =
  "stroke-(--mark-live) [stroke-linecap:round] [stroke-dasharray:0_100] animate-mark-draw motion-reduce:animate-none motion-reduce:[stroke-dasharray:42_58]";

/** Writing: the tail in tangerine, nodding; still, held a step out. */
export const MARK_TAIL_LIVE =
  "fill-(--mark-live) stroke-(--mark-live) [stroke-width:1.2] [stroke-linejoin:round] animate-mark-nod motion-reduce:animate-none motion-reduce:[transform:translate(-1px,1px)]";

/** Done: ring and tail as one line, muted and still (the person's change to the mockup's filled bubble). */
export const MARK_OUTLINE = "fill-none stroke-(--mark-ink) [stroke-width:2.4] [stroke-linejoin:round]";

/** Held for a free place: the ring in dots, muted and still (no tangerine: nothing is alive), over the filled tail. */
export const MARK_HELD = "fill-none stroke-(--mark-ink) [stroke-width:3] [stroke-linecap:round] [stroke-dasharray:0.1_12.4]";

/** An error: the ring left open at the top right, round-capped. */
export const MARK_BROKEN = "fill-none stroke-(--mark-ink) [stroke-width:3] [stroke-linecap:round] [stroke-dasharray:76_24]";
