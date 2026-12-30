// The Files tab's tree, kept by the view: each folder's entries once listed, which folders are
// open, and the visible rows flattened for the virtual `ui-tree` (a closed folder costs nothing).
// Pure: no worker, no calls; the tab (tab.ts) lists folders and feeds them in.

import { TreeRows, type TreeItem } from "@papote/plugin/view";
import type { Entry } from "../shared/types.ts";
import { entryShown, type TreeFilter } from "./treeOptions.ts";

/** One visible row. `key` is the path relative to the workspace, `/`-separated. */
export interface Row {
  key: string;
  name: string;
  depth: number;
  dir: boolean;
  expanded: boolean;
  /** Excluded, or inside an excluded folder: drawn dimmed. */
  dim: boolean;
  /** The row standing for entries a folder did not list: `more` of them. */
  more?: number;
}

/** The key of a folder's "more" row: a NUL cannot be in a file name. */
const moreKey = (dir: string) => `${dir}\u0000more`;

/** The path of `name` in folder `dir` (`""` is the workspace folder). */
export const join = (dir: string, name: string) => (dir === "" ? name : `${dir}/${name}`);

/** The folders above `path`, outermost first: `a/b/c.rs` gives `a`, `a/b`. */
export function ancestors(path: string): string[] {
  const parts = path.split("/");
  return parts.slice(0, -1).map((_, i) => parts.slice(0, i + 1).join("/"));
}

interface Folder {
  entries: Entry[];
  more: number;
}

/** What a row draws, besides its key, depth and state. */
interface RowValue {
  name: string;
  dir: boolean;
  dim: boolean;
  more?: number;
}

/** The filter of a tree made without one: every entry shows. Frozen, as every such tree shares it. */
const SHOW_ALL: TreeFilter = Object.freeze({ showIgnored: true, showHidden: true });

export class FileTree {
  private readonly folders = new Map<string, Folder>();
  private readonly model = new TreeRows<RowValue>(() => this.itemsOf("", false));
  private flat: Row[] | null = null;
  private compare: (a: string, b: string) => number;
  private readonly filter: TreeFilter;

  /**
   * `compare` orders names within a folder (the locale's collation); folders come first. `filter`
   * (read at every listing, so changing it needs `refilter`) says which entries show.
   */
  constructor(compare: (a: string, b: string) => number, filter: TreeFilter = SHOW_ALL) {
    this.compare = compare;
    this.filter = filter;
  }

  /** The filter changed: the rows are made again. */
  refilter(): void {
    this.changed();
  }

  /** Keeps a folder's entries, replacing those it had. */
  setFolder(dir: string, entries: readonly Entry[], more = 0): void {
    const sorted = [...entries].sort((a, b) => Number(b.dir) - Number(a.dir) || this.compare(a.name, b.name));
    this.folders.set(dir, { entries: sorted, more });
    this.changed();
  }

  /** Whether the folder's entries are known. */
  listed(dir: string): boolean {
    return this.folders.has(dir);
  }

  /** The folders whose entries are known, outermost first (the workspace folder, `""`, first). */
  listedFolders(): string[] {
    const depth = (dir: string) => (dir === "" ? 0 : dir.split("/").length);
    return [...this.folders.keys()].sort((a, b) => depth(a) - depth(b));
  }

  /** Whether the folder `dir` is still among its parent's listed entries (the workspace folder always is). */
  inParent(dir: string): boolean {
    if (dir === "") return true;
    const cut = dir.lastIndexOf("/");
    const parent = this.folders.get(cut < 0 ? "" : dir.slice(0, cut));
    const name = dir.slice(cut + 1);
    return parent !== undefined && parent.entries.some((e) => e.dir && e.name === name);
  }

  /** Forgets a folder's entries (it is gone from disk): it is listed again when next opened. */
  forget(dir: string): void {
    if (this.folders.delete(dir)) this.changed();
  }

  isOpen(dir: string): boolean {
    return this.model.isOpen(dir);
  }

  /** Opens or closes a folder; its rows show once it is listed. */
  setOpen(dir: string, open: boolean): void {
    this.model.setOpen(dir, open);
    this.flat = null;
  }

  /** Orders every folder again by `compare` (the locale changed). */
  setCompare(compare: (a: string, b: string) => number): void {
    this.compare = compare;
    for (const [dir, f] of this.folders) this.setFolder(dir, f.entries, f.more);
  }

  /** The visible rows, top to bottom. */
  rows(): readonly Row[] {
    this.flat ??= this.model.rows().map((r) => ({ key: r.key, depth: r.depth, expanded: r.expanded, ...r.value }));
    return this.flat;
  }

  /** The index of the row `key`, or -1 when it is not visible. */
  indexOf(key: string): number {
    return this.model.indexOf(key);
  }

  /** The visible row `key`. */
  row(key: string): Row | undefined {
    return this.rows().find((r) => r.key === key);
  }

  /** Whether `key` is a visible file's or folder's row (not a "more" row). */
  isEntry(key: string): boolean {
    const r = this.row(key);
    return r !== undefined && r.more === undefined;
  }

  /** Whether `key` is a visible file's row. */
  isFile(key: string): boolean {
    return this.isEntry(key) && this.row(key)?.dir === false;
  }

  /** The folder a new entry goes in, from the row `at`: the folder itself, or the file's folder (`""`, the workspace folder, for none). */
  folderAt(at: string | null): string {
    if (at === null) return "";
    if (this.row(at)?.dir) return at;
    const cut = at.lastIndexOf("/");
    return cut < 0 ? "" : at.slice(0, cut);
  }

  private changed(): void {
    this.model.invalidate();
    this.flat = null;
  }

  /** The nodes of folder `dir`: its entries, then the row for those it did not list. */
  private itemsOf(dir: string, dim: boolean): TreeItem<RowValue>[] {
    const folder = this.folders.get(dir);
    if (!folder) return [];
    const items = folder.entries.filter((e) => entryShown(e, this.filter)).map((e): TreeItem<RowValue> => {
      const key = join(dir, e.name);
      const rowDim = dim || e.excluded !== undefined;
      const value: RowValue = { name: e.name, dir: e.dir, dim: rowDim };
      return e.dir ? { key, value, children: () => this.itemsOf(key, rowDim) } : { key, value };
    });
    if (folder.more > 0) items.push({ key: moreKey(dir), value: { name: "", dir: false, dim: true, more: folder.more } });
    return items;
  }
}
