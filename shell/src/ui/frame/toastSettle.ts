// A toast arriving at the stack's corner (Toasts.tsx, the newest nearest it) pushes the others
// away from it, and one closing nearer the corner lets them come back; another corner, or a
// phone's width, moves them all: a press aimed at a toast just before it moved would land on
// another, or on another button of it. So a pointer's press on a toast that moved in the last
// `SETTLE_MS` is dropped; the keyboard's (`detail` 0) is not, as the focus moves with its toast.

import { createEffect } from "solid-js";

/** How long after a toast moved a pointer's press on it counts as aimed before the move. */
export const SETTLE_MS = 400;

/** The toasts whose place in the stack changed from `before` to `after`; a new one has none to change. */
export function movedIds(before: readonly number[], after: readonly number[]): number[] {
  return after.filter((id, i) => {
    const was = before.indexOf(id);
    return was !== -1 && was !== i;
  });
}

/**
 * Follows the stack's order (toast ids, nearest its corner's edge first) and where the stack stands
 * (`place`, any name for it), and answers whether a click on a toast should be dropped: a
 * pointer's, on one that moved under it a moment ago.
 */
export function createSettleGuard(order: () => readonly number[], place: () => string, now: () => number = Date.now): (id: number, e: MouseEvent) => boolean {
  const movedAt = new Map<number, number>();
  let before: readonly number[] = [];
  let stood: string | null = null;
  createEffect(() => {
    const after = order();
    const stands = place();
    const at = now();
    // The stack elsewhere: every toast it already held moved with it.
    const moved = stands === stood ? movedIds(before, after) : before.filter((id) => after.includes(id));
    for (const id of moved) movedAt.set(id, at);
    for (const id of movedAt.keys()) if (!after.includes(id)) movedAt.delete(id);
    before = [...after];
    stood = stands;
  });
  return (id, e) => {
    const at = movedAt.get(id);
    return e.detail > 0 && at !== undefined && now() - at < SETTLE_MS;
  };
}
