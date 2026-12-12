// The workspace a view is told in its `init` (`init.workspace`, wiki: Remote rendering,
// "Lifecycle"): its slug and its name, read once when the view starts. Pure: the caller passes
// the workspaces list (state/client.ts `workspaces`).

import type { WorkspaceEntry } from "@bindings/WorkspaceEntry";
import type { ViewWorkspace } from "./protocol";

/**
 * `{ slug, name }` of the workspace `slug` in `list`; its name is the slug while the list does
 * not hold it yet (not loaded, or a workspace just made). Undefined for no workspace (`""`).
 */
export function viewWorkspaceOf(slug: string, list: readonly Pick<WorkspaceEntry, "slug" | "name">[]): ViewWorkspace | undefined {
  if (slug === "") return undefined;
  const entry = list.find((w) => w.slug === slug);
  return { slug, name: entry?.name ?? slug };
}
