// Safe mode: Papote starts with no plugin's interface changes and no page-runtime view, so a power
// plugin that breaks the window can be removed or fixed (wiki: Plugin sandbox › Safe mode). Worker
// views and everything else work as usual.
//
// It is on when the desktop app says so (`window.__PAPOTE_SAFE_MODE__`: `--safe-mode`,
// `PAPOTE_SAFE_MODE=1`, or Shift held as the app started), when the address has `?safe-mode` (a
// browser), or when Shift is pressed while the boot screen shows (main.tsx listens until the shell
// starts). It never changes once the shell has started.

import { createSignal } from "solid-js";

declare global {
  interface Window {
    /** Defined `true` by the desktop app in safe mode, never writable. */
    __PAPOTE_SAFE_MODE__?: boolean;
  }
}

/** Whether the app's flag or the address asks for safe mode: only `true` counts, and `safe-mode` among the query's keys. */
export function launchedInSafeMode(flag: unknown, search: string): boolean {
  return flag === true || new URLSearchParams(search).has("safe-mode");
}

const fromLaunch = typeof window !== "undefined" && launchedInSafeMode(window.__PAPOTE_SAFE_MODE__, window.location.search);
const [shiftAtBoot, setShiftAtBoot] = createSignal(false);

/** Whether Papote runs in safe mode: no interface change and no page-runtime view of any plugin. */
export function safeMode(): boolean {
  return fromLaunch || shiftAtBoot();
}

/**
 * Listens for Shift while the boot screen shows: a `keydown` with `shiftKey` (a held key repeats)
 * turns safe mode on. Call what it answers when the shell starts: Shift means nothing after.
 */
export function watchShiftAtBoot(target: EventTarget = window): () => void {
  const onKey = (event: Event) => {
    if (event instanceof KeyboardEvent && event.shiftKey) setShiftAtBoot(true);
  };
  target.addEventListener("keydown", onKey, true);
  return () => { target.removeEventListener("keydown", onKey, true); };
}

/** The banner's words, under the top bar while safe mode is on. */
export const SAFE_MODE_TEXT = "Safe mode: plugins' interface changes are off. Remove or fix a plugin in Settings › Plugins, then restart Papote.";
