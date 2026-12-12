// `badge.changed`: a plugin's backend tells the shell a rail badge it lends (`shell.pane`'s
// `badge.handler`) has another value now. The backend sends the view event `badge.changed`
// (`pushEvent("badge.changed", { pane? })`); the shell asks the badge's handler again at once,
// instead of waiting for the plugin to restart. `pane` names one pane by its id; without it every
// badge of that plugin is asked again. Nothing is stored: a badge asked while no one listens is
// asked when its pane is drawn.

import type { PluginEventParams } from "@bindings/PluginEventParams";

/** The view event a backend sends to say a badge changed. */
export const BADGE_CHANGED = "badge.changed";

/** Whether `event` says the badge of `pane` of `plugin` in `workspace` changed. */
export function isBadgeChanged(event: PluginEventParams, workspace: string, plugin: string, pane: string): boolean {
  if (event.name !== BADGE_CHANGED || event.workspace !== workspace || event.plugin !== plugin) return false;
  const data: unknown = event.data;
  if (typeof data !== "object" || data === null) return true;
  const named = (data as { pane?: unknown }).pane;
  return typeof named !== "string" || named === pane;
}
