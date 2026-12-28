// The scheduling core of progressive mounting: a count of items not drawn yet, that goes down by
// a chunk per idle step until every item is drawn.

import { createSignal, onCleanup, untrack, type Accessor } from "solid-js";

/** Runs `run` when the browser is idle; returns what cancels it. */
export function whenIdle(run: () => void): () => void {
  if (typeof requestIdleCallback === "function") {
    const handle = requestIdleCallback(run, { timeout: 50 });
    return () => { cancelIdleCallback(handle); };
  }
  const handle = setTimeout(run, 0);
  return () => { clearTimeout(handle); };
}

export interface ProgressiveHold {
  /** How many items are not drawn yet. */
  held: Accessor<number>;
  /** Draws the rest now. */
  showAll: () => void;
}

/** A count of `initialHeld` items held back, released `chunk` at a time as the browser is idle; cleanup cancels the steps. */
export function createProgressiveHold(
  initialHeld: number,
  options: { chunk?: number; schedule?: (run: () => void) => () => void } = {},
): ProgressiveHold {
  const { chunk = 10, schedule = whenIdle } = options;
  const [held, setHeld] = createSignal(Math.max(0, initialHeld));
  let cancel: (() => void) | undefined;

  const stop = () => { cancel?.(); cancel = undefined; };
  const step = () => {
    cancel = undefined;
    setHeld((n) => Math.max(0, n - chunk));
    if (untrack(held) > 0) cancel = schedule(step);
  };
  const showAll = () => { stop(); setHeld(0); };

  if (untrack(held) > 0) cancel = schedule(step);
  onCleanup(stop);
  return { held, showAll };
}
