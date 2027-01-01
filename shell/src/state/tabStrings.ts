// The words of the workspace's tabs (ui/frame/TabsRail.tsx, and the compact top bar's strip,
// HeaderTabs.tsx): their own menu items, the "All tabs" list, the rail's Marketplace link and collapse button, and the
// shown tab's page heading, by key, in one place (the shell has no i18n layer yet: wiki, UI
// component guidelines, "What exists"). Nothing is concatenated.

import { fill } from "./catalog";

const EN = {
  "strip.label": "Main tabs, lent by the workspace's plugins",
  "menu.left": "Move left",
  "menu.right": "Move right",
  "menu.up": "Move up",
  "menu.down": "Move down",
  "menu.hide": "Hide tab",
  "experimental": "Experimental plugin: it may change or break.",
  "all.button": "All tabs",
  "all.buttonHidden": "All tabs: {title} is open, hidden from the tabs",
  "all.buttonAway": "All tabs: {title} is open, scrolled out of view",
  "all.buttonMore": "All tabs: {count} more out of view",
  "all.moreBadge": "+{count}",
  "all.list": "All tabs",
  "all.hide": "Hide {title}",
  "all.show": "Show {title}",
  "all.hidden": "Hidden",
  "all.reset": "Reset order",
  "all.keys": "Space shows or hides the tab.",
  "all.filter": "Find a tab",
  "all.filterKeys": "Down arrow goes to the tabs found; Enter opens the first.",
  "all.noMatch": "No tab matches “{query}”.",
  "all.loading": "Loading…",
  "all.none": "No tab yet.",
  // The tabs rail's foot: the link to the plugins' Marketplace, and the button that shows its
  // icons alone, or its labels again.
  "rail.marketplace": "Marketplace",
  "rail.collapse": "Collapse sidebar",
  "rail.expand": "Expand sidebar",
  // The shown tab's level-one heading in the work area, read by screen readers alone (ui/frame/PageHeading.tsx).
  "page.heading": "{title} in {workspace}",
  // In a narrow work area the tab's pane and its page take turns (ui/frame/WorkArea.tsx): the
  // page's button back to the pane, named by the pane's title.
  "pane.back": "Back to {pane}",
  "pane.showPage": "Show {tab}",
} as const;

export type TabStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function tabt(key: TabStringKey, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
