// Whether Papote's window is in front (visible and focused) and whether it is visible at all, as
// signals: the notifications ask it (a sound only while not in front, a desktop notification only
// then, a toast's time counting only while in front, nothing for the conversation on screen).

import { createSignal } from "solid-js";

function visibleNow(): boolean {
  return typeof document === "undefined" || document.visibilityState === "visible";
}

function frontNow(): boolean {
  return visibleNow() && typeof document !== "undefined" && document.hasFocus();
}

const [visible, setVisible] = createSignal(visibleNow());
const [front, setFront] = createSignal(frontNow());

/** The window is visible (not minimised, not a hidden tab). */
export const appVisible = visible;
/** The window is visible and has the focus. */
export const appInFront = front;

let started = false;

/** Follows focus and visibility; once. */
export function followAppFront(): void {
  if (started || typeof window === "undefined") return;
  started = true;
  const update = () => {
    setVisible(visibleNow());
    setFront(frontNow());
  };
  window.addEventListener("focus", update);
  window.addEventListener("blur", update);
  document.addEventListener("visibilitychange", update);
}
