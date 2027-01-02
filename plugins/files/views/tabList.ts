// The open files of the Files tab, in the order of their tabs, and which one is current (wiki:
// Files plugin › The tab). Pure: the strip (editorTabs.ts) draws it, the tab (tab.ts) decides when
// a file opens or closes. Every file opened gets its own tab, added after the current one; there
// is no preview tab that the next file replaces.

import { dirOf, moved, nameOf, within } from "./address.ts";

/** The tabs of a root not shown: kept as they were, to come back when it is shown again. */
export interface TabsKept {
  paths: readonly string[];
  current: string | null;
}

/** `kept` after a file or folder was renamed or moved: its tabs follow; one landing on an open file merges. */
export function renameKept(kept: TabsKept, from: string, to: string): TabsKept {
  const paths: string[] = [];
  for (const p of kept.paths) {
    const q = moved(p, from, to);
    if (!paths.includes(q)) paths.push(q);
  }
  const current = kept.current !== null && within(kept.current, from) ? moved(kept.current, from, to) : kept.current;
  return { paths, current };
}

export class TabList {
  private list: string[] = [];
  private now: string | null = null;

  /** The tabs as they are, to keep while another root is shown. */
  keep(): TabsKept {
    return { paths: [...this.list], current: this.now };
  }

  /** The tabs of another root, as kept (none: no tab). */
  restore(kept: TabsKept | undefined): void {
    this.list = kept ? [...kept.paths] : [];
    this.now = kept?.current ?? null;
  }

  /** The open files, in tab order. */
  get paths(): readonly string[] {
    return this.list;
  }

  /** The file shown; null while the pane shows none (the tab's root). */
  get current(): string | null {
    return this.now;
  }

  has(path: string): boolean {
    return this.list.includes(path);
  }

  /** Opens `path`: a new tab after the current one (at the end with none), or the open one. */
  open(path: string): void {
    if (!this.has(path)) {
      const at = this.now === null ? this.list.length : this.list.indexOf(this.now) + 1;
      this.list.splice(at, 0, path);
    }
    this.now = path;
  }

  /** Adds a tab for `path` at the end, unless it has one; the current tab stays. */
  add(path: string): void {
    if (!this.has(path)) this.list.push(path);
  }

  /** Makes an open file current, or none (`null`). */
  setCurrent(path: string | null): void {
    if (path === null || this.has(path)) this.now = path;
  }

  /**
   * Closes `path`'s tab and answers the current one after: the same when another closed; for the
   * current one, its right neighbour, else its left; null for none left.
   */
  close(path: string): string | null {
    const i = this.list.indexOf(path);
    if (i < 0) return this.now;
    this.list.splice(i, 1);
    if (this.now === path) this.now = this.list[i] ?? this.list[i - 1] ?? null;
    return this.now;
  }

  /** The tabs but `path`'s. */
  others(path: string): string[] {
    return this.list.filter((p) => p !== path);
  }

  /** The tabs right of `path`'s. */
  rightOf(path: string): string[] {
    const i = this.list.indexOf(path);
    return i < 0 ? [] : this.list.slice(i + 1);
  }

  /** Moves `path`'s tab to index `to`, kept within the strip. */
  reorder(path: string, to: number): void {
    const i = this.list.indexOf(path);
    if (i < 0) return;
    this.list.splice(i, 1);
    this.list.splice(Math.max(0, Math.min(this.list.length, to)), 0, path);
  }

  /** A file or folder was renamed or moved: its tabs follow; one landing on an open file merges. */
  renamed(from: string, to: string): void {
    this.restore(renameKept(this.keep(), from, to));
  }

  /**
   * The folder to show beside `path`'s name, when another open file has the same name (`""` for
   * the workspace's top); null when its name alone is clear.
   */
  folderShown(path: string): string | null {
    const name = nameOf(path);
    return this.list.some((p) => p !== path && nameOf(p) === name) ? dirOf(path) : null;
  }
}
