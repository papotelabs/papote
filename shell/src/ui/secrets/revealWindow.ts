// Show's window for a secret's value (wiki: Secrets › The shell), shared by the `secret` card
// and a plugin's secret setting: the value is written into one element of the page, never into a
// signal or a store, and wiped after 30 s, on Hide, when its owner goes (leaving the conversation
// or the settings page) and when Papote loses focus or is hidden. A value that comes back after
// that is never written. Call it in the owner's component: its listeners end with it.

import { createSignal, onCleanup, type Accessor } from "solid-js";
import { browserTimers, createCountdown, type Timers } from "../../state/secretReveal";

export interface RevealWindow {
  /** Whether a value is on the page now. */
  shown: Accessor<boolean>;
  /** Seconds left before it hides; 0 when hidden. */
  left: Accessor<number>;
  /** The element the value is written into (a `ref`). */
  target: (el: HTMLElement) => void;
  /** Writes `value` and starts the 30 s, unless the owner went or Papote is away: whether it did. */
  show: (value: string) => boolean;
  /** Wipes the value from the page. */
  hide: () => void;
}

export function createRevealWindow(timers: Timers = browserTimers): RevealWindow {
  const [shown, setShown] = createSignal(false);
  let el: HTMLElement | undefined;
  let disposed = false;
  const wipe = () => {
    if (el) el.textContent = "";
    setShown(false);
  };
  const countdown = createCountdown(wipe, timers);
  const hide = () => {
    countdown.stop();
    wipe();
  };
  const away = () => { if (shown()) hide(); };
  const hidden = () => { if (document.visibilityState === "hidden") away(); };
  window.addEventListener("blur", away);
  document.addEventListener("visibilitychange", hidden);
  onCleanup(() => {
    disposed = true;
    window.removeEventListener("blur", away);
    document.removeEventListener("visibilitychange", hidden);
    hide();
  });
  const show = (value: string) => {
    if (disposed || el === undefined || !document.hasFocus() || document.visibilityState === "hidden") return false;
    el.textContent = value;
    setShown(true);
    countdown.start();
    return true;
  };
  return { shown, left: countdown.left, target: (e) => { el = e; }, show, hide };
}
