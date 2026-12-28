// How many page-runtime views are mounted in the window now (ui/plugins/PageView.tsx): while any is,
// plugin code shares the window with the shell, and the consent cards move to their own layer
// (wiki: Plugin sandbox › The line). Once any plugin page view or `ui` module has run, the window
// stays marked until it is reloaded: code that ran may have left a listener or a replaced function
// behind after its view is gone, so the consent layer and the trusted-press rule stay on.

import { createSignal } from "solid-js";

const [count, setCount] = createSignal(0);
const [ran, setRan] = createSignal(false);

/** How many page views are mounted. */
export function pageViewsMounted(): number {
  return count();
}

/** Whether plugin code (a page view or a `ui` module) has run in this window since it loaded; reactive. */
export function pluginCodeRan(): boolean {
  return ran();
}

/** A plugin's page view or `ui` module is about to run: the window stays marked until reload. */
export function notePluginCodeRan(): void {
  setRan(true);
}

/** Clears the mark. For tests only: in a build it does nothing, so no code can clear it short of a reload. */
export function resetPluginCodeRanForTests(): void {
  if (import.meta.env.MODE !== "test") return;
  setRan(false);
}

/** A page view was mounted; call what it answers when it goes (once). */
export function pageViewMounted(): () => void {
  notePluginCodeRan();
  setCount((n) => n + 1);
  let done = false;
  return () => {
    if (done) return;
    done = true;
    setCount((n) => n - 1);
  };
}
