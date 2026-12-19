// The root the Files tab shows: the workspace folder, or the worktree the address names (`wt`,
// root.ts). Switching keeps what each root has of its own (tabs, unsaved buffers, the editors'
// places, the tree's open folders) and closes or clears what was asked at the root left: the
// dialogs, Ctrl P, the References, the Outline, the places Back goes to. A worktree found gone falls back to the main checkout.

import { navigate, toast } from "@papote/plugin/view";
import { isFileInfo } from "../shared/types.ts";
import type { PathDialog } from "./dialogs.ts";
import type { Explorer } from "./explorer.ts";
import type { FilePane } from "./filePane.ts";
import type { OpenFiles } from "./openFiles.ts";
import type { OutlineSide } from "./outlineSide.ts";
import type { PlaceHistory } from "./placeHistory.ts";
import type { QuickOpen } from "./quickOpen.ts";
import type { ReferencesSide } from "./referencesSide.ts";
import { call, rootKey, setWorktree, worktree } from "./root.ts";
import type { SearchSide } from "./searchSide.ts";
import type { Strings } from "./strings.ts";
import { reason } from "./util.ts";
import type { ViewMemory } from "./viewState.ts";

/** The parts of the tab a switch goes through. */
export interface RootParts {
  strings(): Strings;
  pane: FilePane;
  views: ViewMemory;
  open: OpenFiles;
  explorer: Explorer;
  searchSide: SearchSide;
  referencesSide: ReferencesSide;
  outlineSide: OutlineSide;
  /** The places visited: the root left has its own, which a switch forgets. */
  history: PlaceHistory;
  quickOpen: QuickOpen;
  pathDialog: PathDialog;
  /** The banner for the root `slug` shows (worktreeBanner.ts). */
  banner(slug: string | null): void;
  /** Shows `path` (null: none) as the current tab, the address following (`replace`). */
  showTab(path: string | null, replace: boolean): Promise<void>;
}

export class RootSwitch {
  /** Root changes run one after another: each leaves the pane and swaps the state of the one before. */
  private switching: Promise<void> = Promise.resolve();
  /** The worktree being given up because it is gone: its calls' failures say nothing more. */
  giving: string | null = null;
  private readonly parts: RootParts;

  constructor(parts: RootParts) {
    this.parts = parts;
  }

  show(next: string | null, keepFile = true): Promise<void> {
    this.switching = this.switching.then(() => this.switchRoot(next, keepFile)).catch((error: unknown) => { console.warn(`files: showing another root failed: ${reason(error)}`); });
    return this.switching;
  }

  /**
   * The tab shows the root `next` (a slug, null for the main checkout). Tabs and buffers belong to
   * their root: the strip, the unsaved buffers, the editors' places and the tree's open folders of
   * each are kept, and nothing is asked or moved. A dialog, Ctrl P or the References of the root
   * left are closed or cleared. The file shown stays when the new root has it (`keepFile`), else
   * the root's last current tab shows, else none; the address follows with a `replace`, its hints
   * dropped. The search on screen runs again; Paste forgets its item.
   */
  private async switchRoot(next: string | null, keepFile: boolean): Promise<void> {
    const p = this.parts;
    if (next === worktree()) return;
    const [from, to] = [rootKey(), rootKey(next)];
    const was = p.pane.current();
    p.pathDialog.cancel();
    p.quickOpen.close();
    p.referencesSide.clear();
    p.outlineSide.clear();
    p.history.clear();
    await p.pane.show(null);
    p.pane.marks.showRoot(from, to);
    p.views.showRoot(from, to);
    p.open.showRoot(from, to);
    setWorktree(next);
    p.banner(next);
    void p.searchSide.rerun();
    await p.explorer.showRoot(from, to);
    // Gone, or another root asked for meanwhile; a file the address opened meanwhile stays.
    const overtaken = () => worktree() !== next || (next !== null && this.giving === next) || p.pane.current() !== null;
    if (overtaken()) return;
    const stays = keepFile && was !== null && (await isFile(was));
    if (overtaken()) return;
    await p.showTab(stays ? was : p.open.tabs.current, true);
  }

  /**
   * A call answered that the worktree shown is gone (ended, discarded, its folder deleted): the
   * address goes back to the main checkout, which the tab shows, never opening its file of the same
   * path. The worktree's tabs with unsaved edits stay in memory, unshown, with their marks and
   * places; the rest of it is forgotten.
   */
  async giveUp(slug: string): Promise<void> {
    const p = this.parts;
    if (this.giving === slug || worktree() !== slug) return;
    this.giving = slug;
    // The path goes too: the main checkout's file of the same path is another file.
    navigate({ path: [], query: {}, worktree: null, replace: true });
    await this.show(null, false);
    const key = rootKey(slug);
    const unsaved = p.open.dropClean(key, p.pane.marks.dirtyAt(key));
    p.explorer.forgetRoot(key);
    if (unsaved === 0) {
      p.pane.marks.forgetRoot(key);
      p.views.forgetRoot(key);
    }
    this.giving = null;
    const s = p.strings();
    toast(unsaved === 0 ? s.t("worktreeGone", { slug }) : s.plural("worktreeGoneUnsaved", unsaved, { slug }), { id: "files-worktree", tone: "warning" });
  }
}

/** Whether `path` is a file of the root shown. */
async function isFile(path: string): Promise<boolean> {
  try {
    return isFileInfo(await call<unknown>("file.info", { path }));
  } catch {
    return false;
  }
}
