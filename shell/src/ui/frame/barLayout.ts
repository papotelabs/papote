// The top bar's layout by the window's width (Topbar.tsx): regular, one row of three columns, the
// search centred, the workspace's tabs not in it but in the tabs rail beside the page
// (WorkspaceView.tsx draws TabsRail.tsx at this layout alone); compact (under the regular
// breakpoint), the header tabs on a row of their own last; narrow (under 44rem), a second row for
// Back and Forward and the plugins' items. The bar moves its own nodes to where each layout draws
// them, rather than CSS `order`, so the keyboard meets them in the order they are seen.

import { createSignal, onCleanup } from "solid-js";
import { BREAKPOINTS } from "../../styles/breakpoints";

export type BarLayout = "regular" | "compact" | "narrow";

/** Tailwind's `max-regular:` and `max-[44rem]:`, which the bar's looks (topbarLook.ts) use. */
export const COMPACT_QUERY = `(width < ${String(BREAKPOINTS.regular)}rem)`;
export const NARROW_QUERY = "(width < 44rem)";

/**
 * The layout, following the window. A width change that moves the focused control keeps the focus
 * on it (a node taken out of the page loses the focus), without scrolling. Without `matchMedia`
 * (jsdom), regular.
 */
export function createBarLayout(): () => BarLayout {
  if (typeof matchMedia !== "function") return () => "regular";
  const compact = matchMedia(COMPACT_QUERY);
  const narrow = matchMedia(NARROW_QUERY);
  const read = (): BarLayout => {
    if (narrow.matches) return "narrow";
    return compact.matches ? "compact" : "regular";
  };
  const [layout, setLayout] = createSignal(read());
  const update = (): void => {
    const had = document.activeElement;
    setLayout(read());
    if (had instanceof HTMLElement && had.isConnected && document.activeElement !== had) had.focus({ preventScroll: true });
  };
  compact.addEventListener("change", update);
  narrow.addEventListener("change", update);
  onCleanup(() => {
    compact.removeEventListener("change", update);
    narrow.removeEventListener("change", update);
  });
  return layout;
}
