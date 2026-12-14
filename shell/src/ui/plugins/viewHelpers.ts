// Small helpers the plugin bridges share: a plugin of the workspace's snapshot by id, and the
// `navigate` of a view that may only go to routes (a pane, a status item, a lent view).

import type { PluginView } from "@bindings/PluginView";
import { routeMove } from "../../plugins/navigate";
import type { NavigateMessage } from "../../plugins/protocol";
import { currentAddress, navigate } from "../../state/router";

/** The plugin's view in its workspace's snapshot, own keys only. */
export function pluginOf(plugins: Record<string, PluginView | null> | undefined, id: string): PluginView | undefined {
  return plugins !== undefined && Object.hasOwn(plugins, id) ? (plugins[id] ?? undefined) : undefined;
}

/**
 * Follows a view's `navigate` (checked already, at most 10 a second) when it names a route or a
 * worktree alone; a `path` or `query` is a tab's alone and is ignored here.
 */
export function goToRoute(m: NavigateMessage): void {
  // A move of `wt` alone keeps the fragment (a message's anchor) too.
  const move = routeMove(m, currentAddress() + location.hash);
  if (move) navigate(move.to, { replace: move.replace, dropWorktree: m.worktree === null });
}
