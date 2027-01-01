// What the Explorer (explorer.ts) is given by the tab and holds while shown, and what it keeps of
// each root's tree across the view's restarts: the open folders and the selected row
// (`files.tree.open`, views/kept.ts), one value per root so one root's never shows on another.

import type { ElementNode, VirtualRows } from "@papote/plugin/view";
import type { PathDialog } from "./dialogs.ts";
import type { EmptyTree } from "./explorerEmpty.ts";
import type { HeaderButtons, SettingsMenu } from "./explorerHeader.ts";
import type { Strings } from "./strings.ts";

/** The `shell.menu` place of a row. */
export const ROW_MENU = "files.tree-row";

/** A root's tree as kept: its open folders and its selected row. */
export interface TreeKept {
  open: string[];
  selected?: string;
}

/** Open folders kept per root, at most; and the longest path kept. */
export const KEPT_FOLDERS = 150;
const MAX_PATH = 400;

const isPath = (v: unknown): v is string => typeof v === "string" && v !== "" && v.length <= MAX_PATH;

/** A root's tree as kept, or undefined for anything else. */
export function readTreeKept(v: unknown): TreeKept | undefined {
  const t = v as Partial<TreeKept> | null;
  if (typeof t !== "object" || t === null || !Array.isArray(t.open)) return undefined;
  const out: TreeKept = { open: [...new Set(t.open.filter(isPath))].slice(0, KEPT_FOLDERS) };
  if (isPath(t.selected)) out.selected = t.selected;
  return out.open.length > 0 || out.selected !== undefined ? out : undefined;
}

/** Where the trees are kept, by root key (root.ts). */
export interface TreeStore {
  get(root: string): TreeKept | undefined;
  set(root: string, value: TreeKept): void;
  delete(root: string): void;
}

/** What `reopenKept` needs of a tree (tree.ts). */
interface ReopenTree {
  inParent(dir: string): boolean;
  isOpen(dir: string): boolean;
  setOpen(dir: string, open: boolean): void;
  isEntry(key: string): boolean;
}

/**
 * Opens again the folders `kept` in `tree`, outermost first, each listed by `list`; one gone,
 * under a closed folder or unreadable stays closed, silently. Stops once `left` (another root is
 * shown). Answers the row kept as selected when it is still there.
 */
export async function reopenKept(tree: ReopenTree, kept: TreeKept | undefined, list: (dir: string) => Promise<void>, left: () => boolean): Promise<string | null> {
  const depth = (dir: string) => dir.split("/").length;
  const above = (dir: string) => dir.split("/").slice(0, -1).map((_, i, parts) => parts.slice(0, i + 1).join("/"));
  for (const dir of [...(kept?.open ?? [])].sort((a, b) => depth(a) - depth(b))) {
    if (left()) return null;
    if (!tree.inParent(dir) || !above(dir).every((a) => tree.isOpen(a))) continue;
    tree.setOpen(dir, true);
    await list(dir).catch(() => { tree.setOpen(dir, false); });
  }
  const selected = kept?.selected;
  return selected !== undefined && tree.isEntry(selected) ? selected : null;
}

/**
 * Writes the open folders (`open`, the root's `""` left out) and the `selected` row of the root
 * `root` to `store` unless they are what was last written (`last`, JSON); answers the new JSON.
 */
export function keepKept(store: TreeStore, root: string, open: readonly string[], selected: string | null, last: string): string {
  const value: TreeKept = { open: open.filter((d) => d !== "").slice(0, KEPT_FOLDERS), ...(selected !== null ? { selected } : {}) };
  const json = JSON.stringify([root, value]);
  if (json === last) return last;
  if (value.open.length === 0 && selected === null) store.delete(root);
  else store.set(root, value);
  return json;
}

/**
 * What the Explorer keeps of each root's tree in `store` (none: nothing kept): the kept folders
 * are opened again once per tree, and only a tree reopened is written (one not read yet would
 * write over what is kept); a draw that changed nothing writes nothing.
 */
export class TreeKeeper<T extends ReopenTree> {
  private readonly reopened = new WeakSet<T>();
  private json = "";
  private readonly store: TreeStore | undefined;

  constructor(store: TreeStore | undefined) {
    this.store = store;
  }

  /** Opens again the folders kept for `root` in `tree` (see `reopenKept`); answers the row kept as selected, still there. */
  async reopen(tree: T, root: string, list: (dir: string) => Promise<void>, left: () => boolean): Promise<string | null> {
    const kept = this.reopened.has(tree) ? undefined : this.store?.get(root);
    try {
      return await reopenKept(tree, kept, list, left);
    } finally {
      this.reopened.add(tree);
    }
  }

  /** The open folders and the selected row of `tree`, the root `root`'s, go to the store when they changed. */
  keep(tree: T, root: string, open: () => readonly string[], selected: string | null): void {
    if (this.store === undefined || !this.reopened.has(tree)) return;
    this.json = keepKept(this.store, root, open(), selected, this.json);
  }
}

/** What the Explorer needs from the tab. */
export interface ExplorerHooks {
  strings(): Strings;
  /** Opens a file (a click, Enter, a new file). */
  open(path: string): unknown;
  /** The file shown in the main area (none: nothing to reveal). */
  shown(): string | null;
  /** Files with unsaved edits, marked in the tree; a rename of one is refused. */
  dirty(): ReadonlySet<string>;
  /** `from` became `to` on disk. */
  renamed(from: string, to: string): unknown;
  /** `from` became `to` on disk in the root `key`, which is not the one shown now (root.ts): its saved tabs, marks and places follow. */
  renamedAt(key: string, from: string, to: string): unknown;
  /** Sends `path` (a file or a folder) to the trash: the Delete key. */
  delete(path: string): unknown;
  dialog: PathDialog;
  /** Where each root's open folders and selected row are kept; none: they live while the view runs. */
  trees?: TreeStore;
}

/** The Explorer's nodes while it is shown: built afresh each time (see `mount`). */
export interface ExplorerUi {
  list: ElementNode<"ui-tree">;
  rows: VirtualRows;
  /** The side's header: its title, the note as its meta line, and its toolbar. */
  header: ElementNode<"ui-page-header">;
  toolbar: ElementNode<"ui-page-toolbar">;
  buttons: HeaderButtons;
  menu: SettingsMenu;
  /** "Nothing here yet." with New file and New folder, over the tree while it has no row. */
  empty: EmptyTree;
}
