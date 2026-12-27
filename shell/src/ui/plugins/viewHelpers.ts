// Small helpers the plugin bridges share: a plugin of the workspace's snapshot by id, and the
// `navigate` of a view: where it leads is followed the same way from a tab and from a view that
// may only go to routes (a pane, a status item, a lent view).

import type { PluginView } from "@bindings/PluginView";
import { routeMove } from "../../plugins/navigate";
import type { NavigateMessage } from "../../plugins/protocol";
import { currentAddress, navigate } from "../../state/router";
import { keepConversationWithin } from "../../state/routes";

/** The plugin's view in its workspace's snapshot, own keys only. */
export function pluginOf(plugins: Record<string, PluginView | null> | undefined, id: string): PluginView | undefined {
  return plugins !== undefined && Object.hasOwn(plugins, id) ? (plugins[id] ?? undefined) : undefined;
}

/**
 * Goes to `to`, where the view's `navigate` `m` leads (`wt` already set as `m.worktree` asks),
 * with its `replace`. A `route` that stays in the workspace shown keeps the open conversation
 * (`c`) and the worktree (`wt`), each unless the route sets it, even to the path already shown
 * (`keepConversationWithin`): the view names a place, not the shell's parameters, so the same
 * route sent twice (a double-click) moves nothing the second time. `worktree: null` asks for the
 * main checkout: `wt` is not put back. A move by `path`, `query` or `worktree` alone was built
 * from the address as it stands and is followed as it is.
 */
export function followNavigate(to: string, m: NavigateMessage): void {
  const dropWorktree = m.worktree === null;
  const kept = m.route === undefined ? to : keepConversationWithin(to, window.location, !dropWorktree);
  navigate(kept, { replace: m.replace === true, dropWorktree });
}

/**
 * Follows a view's `navigate` (checked already, at most 10 a second) when it names a route or a
 * worktree alone, as `followNavigate` does; a `path` or `query` is a tab's alone and is ignored
 * here.
 */
export function goToRoute(m: NavigateMessage): void {
  // A move of `wt` alone keeps the fragment (a message's anchor) too.
  const move = routeMove(m, currentAddress() + location.hash);
  if (move) followNavigate(move.to, m);
}
