// How many page-runtime views are mounted in the window now (ui/plugins/PageView.tsx): while any is,
// plugin code shares the window with the shell, and the consent cards move to their own layer
// (wiki: Plugin sandbox › The line).

import { createSignal } from "solid-js";

const [count, setCount] = createSignal(0);

/** How many page views are mounted. */
export function pageViewsMounted(): number {
  return count();
}

/** A page view was mounted; call what it answers when it goes (once). */
export function pageViewMounted(): () => void {
  setCount((n) => n + 1);
  let done = false;
  return () => {
    if (done) return;
    done = true;
    setCount((n) => n - 1);
  };
}
