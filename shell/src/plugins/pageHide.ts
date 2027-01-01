// The window being hidden, told to the running plugin views (`flush`, wiki: Remote rendering):
// `visibilitychange` to hidden comes while the page still lives (minimised, another app in front)
// and is also the first step of a reload or a quit, then `pagehide`. A view told so writes what
// waits in its debounce (its kept state's typed text) the normal way. A reload of a window in front
// gives the worker no time to answer: what it had not written by then may still be lost.

const listeners = new Set<() => void>();
let installed = false;

function tellAll(): void {
  for (const fn of [...listeners]) {
    try {
      fn();
    } catch (error) {
      console.warn("Papote: a view could not be told the window is hidden", error);
    }
  }
}

function install(): void {
  if (installed || typeof document === "undefined" || typeof window === "undefined") return;
  installed = true;
  document.addEventListener("visibilitychange", () => { if (document.visibilityState === "hidden") tellAll(); });
  window.addEventListener("pagehide", tellAll);
}

/** Calls `fn` each time the window is being hidden or left, until the answer is called. */
export function onPageHide(fn: () => void): () => void {
  install();
  listeners.add(fn);
  return () => { listeners.delete(fn); };
}
