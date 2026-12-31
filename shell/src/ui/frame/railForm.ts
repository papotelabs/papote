// The tabs rail's form (TabsRail.tsx) and the room it takes, by the window's width and the
// person's collapse (state/layout.ts's `tabsCollapsed`): from 90rem (about 1440 px) each tab is
// its icon beside its label, 176 px wide (`labels`); narrower, its icon over its label, 72 px
// (`stacked`); collapsed, its icon alone, 48 px (`icons`), at any width. Expanding again gives the
// form the width fits. The top bar's brand box takes the same width, so the logo stands over the
// rail. Under the compact breakpoint there is no rail: the tabs stay in the top bar (barLayout.ts).

import { createSignal, onCleanup } from "solid-js";

export type RailForm = "labels" | "stacked" | "icons";

/** Under this width the labelled rows give way to the icon-over-label form. */
export const RAIL_NARROW_QUERY = "(width < 90rem)";

/** Each form's width in CSS pixels, its border included. */
export const RAIL_WIDTH: Record<RailForm, number> = { labels: 176, stacked: 72, icons: 48 };

/** The form for a collapse and a window narrower than RAIL_NARROW_QUERY or not. Pure. */
export function railForm(collapsed: boolean, narrowWindow: boolean): RailForm {
  if (collapsed) return "icons";
  return narrowWindow ? "stacked" : "labels";
}

/** Whether the window is under RAIL_NARROW_QUERY, following it; without `matchMedia` (jsdom), not. */
export function createRailNarrow(): () => boolean {
  if (typeof matchMedia !== "function") return () => false;
  const query = matchMedia(RAIL_NARROW_QUERY);
  const [narrow, setNarrow] = createSignal(query.matches);
  const update = (): void => { setNarrow(query.matches); };
  query.addEventListener("change", update);
  onCleanup(() => { query.removeEventListener("change", update); });
  return narrow;
}
