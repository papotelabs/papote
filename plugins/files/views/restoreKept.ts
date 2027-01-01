// What the Files tab kept (kept.ts) is taken back in its `onInit` (tab.ts), once read and before
// the side, the tree or a file is drawn: the side shown and the Search side's query and options
// (its search runs again; results are never kept), the places Back goes to when they were walked
// in this root, and the path dialog left open with what was typed in it.

import { send } from "@papote/plugin/view";
import { isFileInfo, isFolderInfo } from "../shared/types.ts";
import type { Explorer } from "./explorer.ts";
import * as kept from "./kept.ts";
import type { PlaceHistory } from "./placeHistory.ts";
import { call, rootKey, worktree } from "./root.ts";
import type { SearchSide } from "./searchSide.ts";
import type { SideTabs } from "./sideTabs.ts";

/** The parts of the tab that take something back. */
export interface KeptParts {
  searchSide: SearchSide;
  sides: SideTabs;
  history: PlaceHistory;
  pane: { current(): string | null };
  explorer: Explorer;
}

/** Takes back what was kept, and draws the side shown first. */
export function restoreKept(p: KeptParts): void {
  p.searchSide.restore();
  p.sides.show(kept.side.get());
  const trail = kept.trail.get();
  if (trail !== null && trail.root === rootKey()) {
    // A file an address opened while the kept state was read stays the place the person is at.
    const now = p.pane.current();
    p.history.restore(trail);
    if (now !== null) p.history.visit(now);
  }
  send(...p.sides.start(p.sides.current));
  void reopenDraft(p.explorer);
}

/** The path dialog left open comes back with its text, at the root it was for; a Rename of an entry gone since does not. */
async function reopenDraft(explorer: Explorer): Promise<void> {
  const draft = kept.pathDraft.get();
  if (draft === null) return;
  if (draft.root !== rootKey()) {
    kept.pathDraft.clear();
    return;
  }
  if (draft.kind !== "rename") {
    explorer.create(draft.kind === "new-folder", null, draft.value);
    return;
  }
  const info = await call<unknown>("file.info", { path: draft.subject }).catch(() => null);
  // Another dialog, or another root, meanwhile: this draft is not the one to show.
  if (kept.pathDraft.get() !== draft || rootKey(worktree()) !== draft.root) return;
  if (isFileInfo(info) || isFolderInfo(info)) explorer.rename(draft.subject, draft.value);
  else kept.pathDraft.clear();
}
