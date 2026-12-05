// The Files tab's tree, kept by the view: each folder's entries once listed, which folders are
// open, and the visible rows flattened for the virtual `ui-tree` (a closed folder costs nothing).
// Pure: no worker, no calls; the tab (tab.ts) lists folders and feeds them in.

import type { Entry } from "../shared/types.ts";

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

export class FileTree {
  private readonly folders = new Map<string, Folder>();
  private readonly open = new Set<string>();
  private flat: Row[] | null = null;
  private compare: (a: string, b: string) => number;

  /** `compare` orders names within a folder (the locale's collation); folders come first. */
  constructor(compare: (a: string, b: string) => number) {
    this.compare = compare;
  }

  /** Keeps a folder's entries, replacing those it had. */
  setFolder(dir: string, entries: readonly Entry[], more = 0): void {
    const sorted = [...entries].sort((a, b) => Number(b.dir) - Number(a.dir) || this.compare(a.name, b.name));
    this.folders.set(dir, { entries: sorted, more });
    this.flat = null;
  }

  /** Whether the folder's entries are known. */
  listed(dir: string): boolean {
    return this.folders.has(dir);
  }

  isOpen(dir: string): boolean {
    return this.open.has(dir);
  }

  /** Opens or closes a folder; its rows show once it is listed. */
  setOpen(dir: string, open: boolean): void {
    if (open) this.open.add(dir);
    else this.open.delete(dir);
    this.flat = null;
  }

  /** Orders every folder again by `compare` (the locale changed). */
  setCompare(compare: (a: string, b: string) => number): void {
    this.compare = compare;
    for (const [dir, f] of this.folders) this.setFolder(dir, f.entries, f.more);
  }

  /** The visible rows, top to bottom. */
  rows(): readonly Row[] {
    if (!this.flat) {
      const out: Row[] = [];
      this.push(out, "", 0, false);
      this.flat = out;
    }
    return this.flat;
  }

  /** The index of the row `key`, or -1 when it is not visible. */
  indexOf(key: string): number {
    return this.rows().findIndex((r) => r.key === key);
  }

  private push(out: Row[], dir: string, depth: number, dim: boolean): void {
    const folder = this.folders.get(dir);
    if (!folder) return;
    for (const e of folder.entries) {
      const key = join(dir, e.name);
      const rowDim = dim || e.excluded !== undefined;
      const expanded = e.dir && this.open.has(key);
      const row: Row = { key, name: e.name, depth, dir: e.dir, expanded, dim: rowDim };
      out.push(row);
      if (expanded) this.push(out, key, depth + 1, rowDim);
    }
    if (folder.more > 0) out.push({ key: moreKey(dir), name: "", depth, dir: false, expanded: false, dim: true, more: folder.more });
  }
}
