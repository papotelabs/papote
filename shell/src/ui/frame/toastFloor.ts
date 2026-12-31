// Keeps the toast stack clear of the composer, whose Send, Done and End sat under the toasts: each
// composer on the page is registered by its `ref` and measured as its size changes. toastAnchor.ts
// reads their boxes and sets `--toast-floor` on the stack (bellLook.ts, STACK) from those under it
// alone (toastPlace.ts, floorOf): at compact width the stack, full width, stands on it; from regular
// width a bottom corner's stack stands on it and a top corner's ends there. With no composer under
// the stack, or a hidden one (its pane is not shown), the variable is removed and the stack keeps
// above the status bar.

import { onCleanup } from "solid-js";
import type { Edges } from "./toastPlace";

const composers = new Set<HTMLElement>();
let changed = (): void => undefined;

/** The composers' boxes now; a hidden one is drawn with no height. */
export function composerBoxes(): Edges[] {
  return [...composers].map((el) => el.getBoundingClientRect());
}

/** Who measures again when a composer comes, goes or resizes (toastAnchor.ts). */
export function onComposersChange(fn: () => void): void {
  changed = fn;
}

/** A composer's root, as its `ref`: measured while it is on the page, forgotten when it goes. */
export function clearOfToasts(el: HTMLElement): void {
  if (typeof ResizeObserver === "undefined") return;
  const observer = new ResizeObserver(() => { changed(); });
  composers.add(el);
  observer.observe(el);
  onCleanup(() => {
    observer.disconnect();
    composers.delete(el);
    changed();
  });
}
