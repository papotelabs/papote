// Whether a plugin view's slot is on screen (wiki: Remote rendering, `hidden` / `visible`;
// Frontend performance principles 9): out of the window's sight (a card or a Dashboard panel
// scrolled away, a slot under `display: none`) or the whole window hidden (minimised, another
// tab of the OS). One IntersectionObserver serves every view. Shown again is told at once;
// hidden only once it has lasted `HIDDEN_AFTER_MS`, so scrolling past a card tells it nothing.

/** How long a view must stay out of sight before it is told `hidden` (chosen). */
export const HIDDEN_AFTER_MS = 1_000;

export interface ShownTimers {
  later: (fn: () => void, ms: number) => unknown;
  cancel: (handle: unknown) => void;
}

const browserTimers: ShownTimers = {
  later: (fn, ms) => setTimeout(fn, ms),
  cancel: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
};

/**
 * What to tell, from each reading of whether the view is shown: `tell(true)` at once when it
 * comes back, `tell(false)` once it has been out of sight `HIDDEN_AFTER_MS` without a break.
 * Starts as shown (what a view assumes until told).
 */
export function createShownGate(tell: (shown: boolean) => void, timers: ShownTimers = browserTimers) {
  let told = true;
  let pending: unknown = null;
  const cancel = () => {
    if (pending !== null) timers.cancel(pending);
    pending = null;
  };
  return {
    update(shown: boolean): void {
      cancel();
      if (shown) {
        if (!told) {
          told = true;
          tell(true);
        }
        return;
      }
      if (!told) return;
      pending = timers.later(() => {
        pending = null;
        told = false;
        tell(false);
      }, HIDDEN_AFTER_MS);
    },
    stop: cancel,
  };
}

/** The elements watched, each with what to call when it enters or leaves the window. */
const watched = new Map<Element, (intersecting: boolean) => void>();
let observer: IntersectionObserver | null = null;

function sharedObserver(): IntersectionObserver {
  observer ??= new IntersectionObserver((entries) => {
    for (const entry of entries) watched.get(entry.target)?.(entry.isIntersecting);
  });
  return observer;
}

/**
 * Watches `el` and calls `onShown` as the gate decides (see {@link createShownGate}). Without
 * IntersectionObserver (tests), the view counts as shown. Returns the stop.
 */
export function observeShown(el: Element, onShown: (shown: boolean) => void): () => void {
  if (typeof IntersectionObserver !== "function" || typeof document === "undefined") return () => undefined;
  const gate = createShownGate(onShown);
  let intersecting = true;
  const update = () => { gate.update(intersecting && document.visibilityState !== "hidden"); };
  watched.set(el, (now) => {
    intersecting = now;
    update();
  });
  sharedObserver().observe(el);
  document.addEventListener("visibilitychange", update);
  return () => {
    gate.stop();
    watched.delete(el);
    observer?.unobserve(el);
    document.removeEventListener("visibilitychange", update);
  };
}
