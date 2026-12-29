// How many times each workspace's folder changed to another (Settings › Workspace › Folder) since
// the page loaded. A plugin view is told its workspace, folder included, when its runtime starts
// (RemoteView, PageView): what it shows of the old folder (Git's branch chip in the top bar) would
// stay until a reload. Its runtime and a pane's badge track this, to start afresh on the new one.
// Read from the `workspaces` topic the shell holds for its life (client.ts), so a view subscribes
// to nothing more.

import { createEffect, createRoot, untrack } from "solid-js";
import { createStore } from "solid-js/store";
import { workspaces } from "./client";

/** A workspace's slug and folder, as the `workspaces` topic lists it. */
interface FolderEntry {
  slug: string;
  /** Absent from a server older than the field: not known, so not a change. */
  folder?: string | null;
}

/**
 * The slugs whose folder is now another than the one `known` holds for them, `known` updated with
 * every folder read. A workspace seen for the first time, or with no folder field, is no change;
 * set, changed and cleared (`null`) are.
 */
export function foldersMoved(known: Map<string, string | null>, entries: readonly FolderEntry[]): string[] {
  const moved: string[] = [];
  for (const entry of entries) {
    if (entry.folder === undefined) continue;
    const before = known.get(entry.slug);
    known.set(entry.slug, entry.folder);
    if (before !== undefined && before !== entry.folder) moved.push(entry.slug);
  }
  return moved;
}

const [epochs, setEpochs] = createStore<Record<string, number>>({});
let watching = false;

/** Follows the folders of the workspaces list, from the first read of an epoch on. */
function watch(): void {
  if (watching) return;
  watching = true;
  const known = new Map<string, string | null>();
  // Its own root, for the page's life: not owned by the view that read first, nor tracked by it.
  untrack(() => {
    createRoot(() => {
      createEffect(() => {
        for (const slug of foldersMoved(known, workspaces.list)) setEpochs(slug, folderCount(slug) + 1);
      });
    });
  });
}

function folderCount(slug: string): number {
  const count = epochs[slug];
  // Only a number: a workspace named `constructor` would otherwise read Object's own function.
  return typeof count === "number" ? count : 0;
}

/** Changes each time `workspace`'s folder changes to another. Read it in a tracking scope. */
export function folderEpoch(workspace: string): number {
  watch();
  return folderCount(workspace);
}
