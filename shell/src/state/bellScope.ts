// What the bell's Delete all clears (state/bell.ts): every entry, one workspace's, or those outside
// any workspace, as the dropdown's workspace picker says. The chips (All, Unread, Needs you) do not
// narrow it, as with Mark all read. Pure.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { NotificationsDismissParams } from "@bindings/NotificationsDismissParams";
import { ALL_WORKSPACES, NO_WORKSPACE } from "./bellRows";

export type ClearScope = { kind: "all" } | { kind: "workspace"; workspace: string } | { kind: "outside" };

/** The scope of the workspace picker's value (`ALL_WORKSPACES`, `NO_WORKSPACE` or a slug). */
export function clearScopeOf(picked: string): ClearScope {
  if (picked === ALL_WORKSPACES) return { kind: "all" };
  if (picked === NO_WORKSPACE) return { kind: "outside" };
  return { kind: "workspace", workspace: picked };
}

/** Whether the scope takes the entry (its age aside). */
export function inClearScope(scope: ClearScope, e: Pick<NotificationParams, "workspace">): boolean {
  if (scope.kind === "all") return true;
  if (scope.kind === "outside") return e.workspace === undefined;
  return e.workspace === scope.workspace;
}

/** `notifications.dismiss`'s params: the scope's entries `through` that id and older. */
export function clearParams(scope: ClearScope, through: string): NotificationsDismissParams {
  if (scope.kind === "workspace") return { through, workspace: scope.workspace };
  if (scope.kind === "outside") return { through, outsideWorkspaces: true };
  return { through };
}

/**
 * Whether Delete all has something to clear in the scope: an entry loaded there, or older ones
 * still on the server (which may hold some). Not while a clearing is on its way.
 */
export function clearable(state: { entries: readonly NotificationParams[]; more: boolean; clearing?: boolean }, scope: ClearScope): boolean {
  if (state.clearing === true) return false;
  return state.more || state.entries.some((e) => inClearScope(scope, e));
}
