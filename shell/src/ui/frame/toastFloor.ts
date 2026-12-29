// Keeps the toast stack clear of the composer, whose Send, Done and End sat under the toasts: each
// composer on the page is measured as its size changes, and what it takes from the window's bottom
// goes to `--toast-floor` (bellLook.ts, STACK): at compact width the stack's bottom edge stands on
// it; from regular width, where the stack hangs from the top (toastAnchor.ts), its height ends
// there. With no composer, or a hidden one (its pane is not shown), the variable is removed and the
// stack keeps above the status bar.

import { onCleanup } from "solid-js";

/** The space left between the composer's top and the newest toast. */
const GAP = 8;
const composers = new Set<HTMLElement>();

/** How far from the window's bottom the stack must end to clear the boxes; 0 when none is shown. */
export function floorOf(boxes: readonly { top: number; height: number }[], windowHeight: number): number {
  let floor = 0;
  for (const b of boxes) if (b.height > 0) floor = Math.max(floor, windowHeight - b.top + GAP);
  return floor;
}

function apply(): void {
  const floor = floorOf([...composers].map((el) => el.getBoundingClientRect()), window.innerHeight);
  const style = document.documentElement.style;
  if (floor > 0) style.setProperty("--toast-floor", `${String(Math.round(floor))}px`);
  else style.removeProperty("--toast-floor");
}

/** A composer's root, as its `ref`: measured while it is on the page, forgotten when it goes. */
export function clearOfToasts(el: HTMLElement): void {
  if (typeof ResizeObserver === "undefined") return;
  const observer = new ResizeObserver(apply);
  composers.add(el);
  observer.observe(el);
  onCleanup(() => {
    observer.disconnect();
    composers.delete(el);
    apply();
  });
}
