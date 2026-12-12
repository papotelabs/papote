// Closing a view's open overlays from the shell (wiki: Remote rendering, `ui-popover`): a status
// item's popover or menu, when the address moves under it. Shown closed at once, then told to the
// view as `close` with the reason, as an Escape or an outside click is. Pure but for the tree.

import type { ClosePayload } from "@papote/plugin";
import type { ViewTree } from "./tree";

/** The tags the shell draws as overlays anchored in the view: closed when the address moves. */
export const ANCHORED_OVERLAYS: ReadonlySet<string> = new Set(["ui-popover", "ui-menu"]);

/** The ids of the tree's popovers and menus that are open. */
export function openOverlays(tree: Pick<ViewTree, "nodes">): string[] {
  const ids: string[] = [];
  for (const [id, node] of Object.entries(tree.nodes)) {
    if (node?.kind === "element" && ANCHORED_OVERLAYS.has(node.tag) && node.props.open === true) ids.push(id);
  }
  return ids;
}

/** What closing needs of a view's runtime. */
export interface OverlayHost {
  tree: Pick<ViewTree, "nodes" | "local">;
  event(node: string, name: string, payload: unknown): void;
}

/** Closes every open popover and menu of the view, telling it why; answers how many it closed. */
export function closeOverlays(host: OverlayHost, reason: ClosePayload["reason"]): number {
  const ids = openOverlays(host.tree);
  for (const id of ids) {
    host.tree.local(id, "open", false);
    host.event(id, "close", { reason });
  }
  return ids.length;
}
