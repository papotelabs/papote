// The words of the header's tab strip (ui/frame/HeaderTabs.tsx): its tabs' own menu items and
// the "All tabs" list, and the shown tab's page heading, by key, in one place (the shell has no i18n layer yet: wiki, UI component
// guidelines, "What exists"). Nothing is concatenated.

import { fill } from "./catalog";

const EN = {
  "strip.label": "Main tabs, lent by the workspace's plugins",
  "menu.left": "Move left",
  "menu.right": "Move right",
  "menu.hide": "Hide tab",
  "experimental": "Experimental plugin: it may change or break.",
  "all.button": "All tabs",
  "all.buttonHidden": "All tabs: {title} is open, hidden from the strip",
  "all.buttonAway": "All tabs: {title} is open, scrolled out of view in the strip",
  "all.list": "All tabs",
  "all.hide": "Hide {title}",
  "all.show": "Show {title}",
  "all.hidden": "Hidden",
  "all.reset": "Reset order",
  "all.keys": "Space shows or hides the tab in the strip.",
  "all.loading": "Loading…",
  "all.none": "No tab yet.",
  // The shown tab's level-one heading in the work area, read by screen readers alone (ui/frame/PageHeading.tsx).
  "page.heading": "{title} in {workspace}",
} as const;

export type TabStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function tabt(key: TabStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
