// Draws the end of a long list first and the rest after, in idle chunks, so opening a long
// conversation shows its newest messages at once instead of waiting for all of them. Every item
// ends up drawn (no windowing): find in page, selection across items and anchors keep working.

import { createMemo, untrack, type Accessor } from "solid-js";
import { createProgressiveHold } from "../lib/progressive";

/** Items drawn at first: about a screenful of the newest messages. */
export const FIRST_SHOWN = 12;
/** Items added per step: small enough for a step to stay under a frame's budget. */
export const CHUNK = 10;

export interface ProgressiveTail<T> {
  /** The items to draw: the last ones at first, then more older ones, until all. */
  shown: Accessor<readonly T[]>;
  /** Mounts the rest now. */
  showAll: () => void;
}

/** The items of `items` to draw, the newest first and the older ones in chunks as the browser is idle. */
export function createProgressiveTail<T>(
  items: Accessor<readonly T[]>,
  options: { first?: number; chunk?: number; schedule?: (run: () => void) => () => void } = {},
): ProgressiveTail<T> {
  const { first = FIRST_SHOWN, chunk = CHUNK, schedule } = options;
  /** The leading items not drawn yet. Items added at the end never change it. */
  const { held, showAll } = createProgressiveHold(untrack(items).length - first, { chunk, schedule });

  const shown = createMemo(() => {
    const all = items();
    // The newest `first` items are always drawn, even when the list shrank below what is held back.
    return all.slice(Math.min(held(), Math.max(0, all.length - first)));
  });
  return { shown, showAll };
}
