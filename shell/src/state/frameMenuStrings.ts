// The words of the frame's right-click menus (the bell, its toasts, the Activity pane, the status
// bar, the right pane bar), by key: the shell has no i18n layer yet (wiki: UI component
// guidelines, "What exists"); catalog.ts fills them. Nothing is concatenated in a component.

import { catalogue } from "./catalog";

const EN = {
  "bell.markRead": "Mark read",
  // Takes one entry out of the bell, as its x does
  "bell.dismiss": "Remove",
  "toast.dismiss": "Dismiss",
  "toast.copy": "Copy text",
  // A count in the Activity pane while older entries, not loaded, may add to it
  "activity.count.more": "{count}+",
  "activity.copyTarget": "Copy target",
  "activity.copyReason": "Copy reason",
  "activity.filter": "Filter",
  "activity.outcome.all": "All outcomes",
  "activity.outcome.refused": "Refused",
  "activity.outcome.failed": "Failed",
  "activity.outcome.revoked": "Revoked",
  "activity.plugin.all": "All plugins",
  "status.pluginSettings": "{plugin} settings",
  "status.workspaceSettings": "Workspace settings",
  "status.notificationSettings": "Notification settings",
  "status.reload": "Reload {plugin}",
  "rail.show": "Show {pane}",
  "rail.hide": "Hide {pane}",
  "rail.collapse": "Collapse to the bar",
} as const;

export type FrameMenuStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const fmt = catalogue(EN).t;
