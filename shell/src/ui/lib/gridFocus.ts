// After a keyboard drop in an editable grid, the view redraws the cell it was told of (`move`,
// `resize`): it may rebuild the cell or the content around the grip, and focus would fall to the
// page. For a short while the grid watches its own subtree and, when focus is on nothing, gives it
// back to the dropped cell's grip (a resize) or handle (a move). It never takes focus the person
// put elsewhere: only from the page's body, and it stops at the first press of the pointer.

import type { GestureMode } from "./gridEdit";

/** How long after a keyboard drop focus is given back. */
export const FOCUS_BACK_MS = 3_000;

/** What the watch needs of the page; the browser's by default, a fake in tests. */
export interface FocusBackEnv {
  /** Focus is on nothing: the body, or an element no longer in the page. */
  lost: () => boolean;
  /** Runs `fn` on each change under `root`; answers the stop. */
  observe: (root: Element, fn: () => void) => () => void;
  /** Runs `fn` once at the first pointer press anywhere; answers the stop. */
  onPress: (fn: () => void) => () => void;
  later: (fn: () => void, ms: number) => () => void;
  /** Runs `fn` once the current change is applied. */
  soon: (fn: () => void) => void;
}

const browserEnv: FocusBackEnv = {
  lost: () => {
    const a = document.activeElement;
    return a === null || a === document.body || !a.isConnected;
  },
  observe: (root, fn) => {
    const observer = new MutationObserver(fn);
    observer.observe(root, { childList: true, subtree: true, attributes: true });
    return () => { observer.disconnect(); };
  },
  onPress: (fn) => {
    document.addEventListener("pointerdown", fn, true);
    return () => { document.removeEventListener("pointerdown", fn, true); };
  },
  later: (fn, ms) => {
    const t = setTimeout(fn, ms);
    return () => { clearTimeout(t); };
  },
  soon: (fn) => { queueMicrotask(fn); },
};

/** The element that takes focus back: the cell's grip, or its handle, of the cell `key` directly in `grid`. */
export function focusBackElement(grid: ParentNode, key: string, mode: GestureMode): HTMLElement | null {
  const cell = `:scope > [data-grid-key="${CSS.escape(key)}"]`;
  const found = grid.querySelector(mode === "resize" ? `${cell} > [data-grid-grip]` : `${cell} [data-grid-handle]`);
  return found instanceof HTMLElement ? found : null;
}

/**
 * Watches `grid` for `FOCUS_BACK_MS` after the drop of cell `key`: on each change, if focus is on
 * nothing, `find()` gets it back. Answers the stop (a new drop, the grid going away).
 */
export function watchFocusBack(grid: Element, find: () => { focus: (options?: FocusOptions) => void } | null, env: FocusBackEnv = browserEnv): () => void {
  let stopped = false;
  const check = () => {
    if (stopped || !env.lost()) return;
    find()?.focus({ preventScroll: true });
  };
  const stops = [
    env.observe(grid, () => { env.soon(check); }),
    env.onPress(() => { stop(); }),
    env.later(() => { stop(); }, FOCUS_BACK_MS),
  ];
  function stop() {
    if (stopped) return;
    stopped = true;
    for (const s of stops) s();
  }
  return stop;
}
