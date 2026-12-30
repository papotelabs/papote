// The status line's measure (state/headFit.ts says which parts leave, in which order): the head's
// width and whether the row holds its parts whole, read again when the head is resized or the
// row's text changes. The parts read `useHeadFit` (the agent chip, the folder chip, the usage
// meter); outside a status line (the start form, Home's prompt) every part is drawn.
//
// A part that leaves the chip is kept for screen readers (`sr-only`), so the chip's name stays
// whole; text that would be cut with an ellipsis carries `data-fit-cut`, which counts as not
// holding.

import { createContext, createEffect, createSignal, onCleanup, useContext } from "solid-js";
import { fitLevel, shownAt, type FitPart } from "../../state/headFit";

/** Whether a part is drawn in the status line it is in. */
export type HeadFit = (part: FitPart) => boolean;

const HeadFitContext = createContext<HeadFit>(() => true);
export const HeadFitProvider = HeadFitContext.Provider;

export function useHeadFit(): HeadFit {
  return useContext(HeadFitContext);
}

/** The attribute that marks drawn text the measure checks for an ellipsis. */
export const FIT_CUT = "data-fit-cut";

/** Whether `row` does not hold its parts whole: wider than its box, or a marked text cut. */
export function overflows(row: HTMLElement): boolean {
  if (row.scrollWidth > row.clientWidth + 1) return true;
  for (const el of row.querySelectorAll<HTMLElement>(`[${FIT_CUT}]`)) {
    if (el.scrollWidth > el.clientWidth + 1) return true;
  }
  return false;
}

function remPx(): number {
  const size = Number.parseFloat(getComputedStyle(document.documentElement).fontSize);
  return size > 0 ? size : 16;
}

/** Runs `fn` before the next paint, once however often it is asked. */
function nextFrame(fn: () => void): { ask: () => void; cancel: () => void } {
  let pending: number | null = null;
  const run = () => { pending = null; fn(); };
  return {
    ask: () => { if (pending === null) pending = requestAnimationFrame(run); },
    cancel: () => { if (pending !== null) cancelAnimationFrame(pending); pending = null; },
  };
}

/**
 * The level `row` is drawn at, measured against `head`'s width; `shows` is what its parts read.
 * Level 0 (everything) until both are laid out.
 */
export function createHeadFit(head: () => HTMLElement | undefined, row: () => HTMLElement | undefined): { level: () => number; shows: HeadFit } {
  const [level, setLevel] = createSignal(0);
  let watch: MutationObserver | undefined;
  const measure = () => {
    const h = head();
    const r = row();
    if (h === undefined || r === undefined) return;
    // Each try is drawn at once (outside an effect, a signal's write updates the page), then read.
    setLevel(fitLevel(h.clientWidth / remPx(), (at) => { setLevel(at); return overflows(r); }));
    // The tries changed the row: those are not changes of its text.
    watch?.takeRecords();
  };
  const frame = nextFrame(measure);
  createEffect(() => {
    const h = head();
    const r = row();
    if (h === undefined || r === undefined) return;
    frame.ask();
    const resize = typeof ResizeObserver === "function" ? new ResizeObserver(() => { frame.ask(); }) : undefined;
    resize?.observe(h);
    watch = typeof MutationObserver === "function" ? new MutationObserver(() => { frame.ask(); }) : undefined;
    watch?.observe(r, { subtree: true, childList: true, characterData: true });
    onCleanup(() => { resize?.disconnect(); watch?.disconnect(); watch = undefined; });
  });
  onCleanup(() => { frame.cancel(); });
  return { level, shows: (part) => shownAt(part, level()) };
}
