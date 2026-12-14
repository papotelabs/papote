// Whether Papote's window is in front (visible and focused) and whether it is visible at all, as
// signals: the notifications ask it (a sound only while not in front, a desktop notification only
// then, a toast's time counting only while in front, nothing for the open conversation while in front).
//
// The window's `focus` and `blur` do not say it all. Once the focus is in a frame of the page (a
// plugin's view, the Browser tab), the window has had its `blur` and hears nothing more: neither
// the person leaving for another program, nor their coming back into the frame. So from a `blur`
// until the window's next `focus`, the page is asked every second (`document.hasFocus()` counts a
// focused frame), and `checkAppFront` asks at once for a caller that decides on the answer.

import { createSignal } from "solid-js";

/** How often the page is asked while the window's own events cannot tell. */
export const FRONT_CHECK_MS = 1_000;

export interface FrontDeps {
  /** Not minimised, not a hidden tab. */
  visible: () => boolean;
  /** The page, or a frame in it, has the focus. */
  focused: () => boolean;
  /** Hears the window's `focus` and `blur`, the document's `visibilitychange`. */
  listen: (event: "focus" | "blur" | "visibilitychange", fn: () => void) => void;
  /** Calls `fn` every `ms`; answers what stops it. */
  every: (fn: () => void, ms: number) => () => void;
}

export function createAppFront(deps: FrontDeps) {
  const frontNow = () => deps.visible() && deps.focused();
  const [visible, setVisible] = createSignal(deps.visible());
  const [front, setFront] = createSignal(frontNow());
  let started = false;
  let stopWatch: (() => void) | null = null;

  /** Asks the page now; answers whether the window is in front. */
  const check = (): boolean => {
    setVisible(deps.visible());
    return setFront(frontNow());
  };
  const watch = () => { stopWatch ??= deps.every(check, FRONT_CHECK_MS); };

  /** Follows focus and visibility; once. */
  const follow = (): void => {
    if (started) return;
    started = true;
    deps.listen("focus", () => {
      stopWatch?.();
      stopWatch = null;
      check();
    });
    deps.listen("blur", () => {
      check();
      watch();
    });
    deps.listen("visibilitychange", check);
    // Opened behind another window: the first press may land in a frame, with no `focus` here.
    if (!check()) watch();
  };

  return { visible, front, check, follow };
}

const app = createAppFront({
  visible: () => typeof document === "undefined" || document.visibilityState === "visible",
  focused: () => typeof document !== "undefined" && document.hasFocus(),
  listen: (event, fn) => {
    if (event === "visibilitychange") document.addEventListener(event, fn);
    else window.addEventListener(event, fn);
  },
  every: (fn, ms) => {
    const timer = setInterval(fn, ms);
    return () => { clearInterval(timer); };
  },
});

/** The window is visible (not minimised, not a hidden tab). */
export const appVisible = app.visible;
/** The window is visible and has the focus, as last heard or asked. */
export const appInFront = app.front;
/** Asks the page now, and answers whether the window is in front: for what decides on it at once. */
export const checkAppFront = app.check;

/** Follows focus and visibility; once. */
export function followAppFront(): void {
  if (typeof window === "undefined") return;
  app.follow();
}

/**
 * Hears the person's own presses in the window (a pointer or a key down, before the page handles
 * them; not one a script makes). Inside a plugin's frame the window hears nothing.
 */
export function onPersonInput(fn: () => void): void {
  if (typeof window === "undefined") return;
  const heard = (e: Event) => { if (e.isTrusted) fn(); };
  window.addEventListener("pointerdown", heard, true);
  window.addEventListener("keydown", heard, true);
}
