// The workspaces Home's cards and the header's switcher list, read from the topic `workspaces`
// (`WorkspacesSnapshot`), so every window follows `workspace.create`, `rename`, `delete` and
// `settings.set` as patches. Pure: client.ts holds the topic and wires it.

import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import type { WorkspacesSnapshot } from "@bindings/WorkspacesSnapshot";
import type { TopicState } from "../api/topics";
import { compareText } from "./compare";

export interface WorkspaceList {
  status: TopicState<unknown>["status"];
  error: string | null;
  list: readonly WorkspaceEntry[];
}

/**
 * The list a topic state gives: deleted ones (`null`) left out, ordered by slug as
 * `workspace.list` is (the server's `ORDER BY slug`, compared by code point as SQLite does), so
 * a map whose keys a browser reorders (a digits-only slug) still lists the same way.
 */
export function workspaceListOf(state: TopicState<WorkspacesSnapshot>): WorkspaceList {
  const map = state.data?.workspaces ?? {};
  const list = Object.values(map)
    .filter((w): w is WorkspaceEntry => w !== null)
    .sort((a, b) => compareText(a.slug, b.slug));
  return { status: state.status, error: state.error, list };
}
