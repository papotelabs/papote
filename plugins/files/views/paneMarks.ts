// What the file pane (filePane.ts) knows of the open files of each root, apart from the file
// shown: which have unsaved edits, which opened read-only, and how each Markdown or SVG file was
// last drawn (markdown.ts). The root shown has its own in use; the others are kept aside
// (perRoot.ts) until shown again, or forgotten when gone.

import type { KeptMap } from "@papote/plugin/view";
import { moved, within } from "./address.ts";
import { ModeMemory } from "./markdown.ts";
import type { Mode } from "./mode.ts";
import { PerRoot } from "./perRoot.ts";

interface Marks {
  dirty: Set<string>;
  readOnly: Set<string>;
  /** Unsaved files whose text the shell kept over a reload and no editor has shown since: see `cold`. */
  cold: Set<string>;
}

const fresh = (): Marks => ({ dirty: new Set<string>(), readOnly: new Set<string>(), cold: new Set<string>() });

export class PaneMarks {
  private now = fresh();
  private readonly roots = new PerRoot(fresh);
  /** How each Markdown or SVG file was last drawn, per root (markdown.ts): kept across the view's restarts when given its kept map. */
  readonly modes: ModeMemory;

  constructor(modes?: KeptMap<Mode>) {
    this.modes = new ModeMemory(modes);
  }

  /** Files whose buffer has unsaved edits, kept in the shell's store. */
  get dirty(): ReadonlySet<string> {
    return this.now.dirty;
  }

  /** Files shown read-only (not UTF-8), so their tabs keep the lock while another is shown. */
  get readOnly(): ReadonlySet<string> {
    return this.now.readOnly;
  }

  /** The tab shows the root `to` instead of `from` (root keys, root.ts). */
  showRoot(from: string, to: string): void {
    this.now = this.roots.swap(from, this.now, to);
    this.modes.showRoot(to);
  }

  /** The unsaved files of a root not shown. */
  dirtyAt(key: string): ReadonlySet<string> {
    return this.roots.get(key)?.dirty ?? new Set<string>();
  }

  /** A root not shown is gone and keeps no unsaved file: what is known of it goes. */
  forgetRoot(key: string): void {
    this.roots.forget(key);
    this.modes.forgetRoot(key);
  }

  /**
   * Whether `path`'s unsaved text is one the shell kept over a reload or a restart and no editor
   * has shown since. The shell kept the text alone, not where it was read: the view sends its
   * editor back to the file's place, as a clean file's (viewState.ts). An unsaved document the
   * shell still holds open keeps its own place.
   */
  cold(path: string): boolean {
    return this.now.cold.has(path);
  }

  /**
   * The documents the shell holds with unsaved edits when the view starts (`unsavedDocuments()`),
   * by root key: `here`'s mark the files now, another root's when it is shown. `cold`: the shell
   * holds the text but no open document of it (its `loaded` is false).
   */
  seedDirty(here: string, docs: readonly { root: string; path: string; cold?: boolean }[]): void {
    for (const { root, path, cold } of docs) {
      const marks = root === here ? this.now : (this.roots.get(root) ?? fresh());
      marks.dirty.add(path);
      if (cold === true) marks.cold.add(path);
      if (root !== here) this.roots.set(root, marks);
    }
  }

  /** Marks `path` dirty or not, as its editor says (so it is no longer `cold`); true when that changed. */
  setDirty(path: string, dirty: boolean): boolean {
    const was = this.now.dirty.has(path);
    this.now.cold.delete(path);
    if (dirty) this.now.dirty.add(path);
    else this.now.dirty.delete(path);
    return was !== dirty;
  }

  /** Marks `path` read-only or not; true when that changed. */
  setReadOnly(path: string, locked: boolean): boolean {
    if (locked === this.now.readOnly.has(path)) return false;
    if (locked) this.now.readOnly.add(path);
    else this.now.readOnly.delete(path);
    return true;
  }

  /** A file or folder was renamed or moved: its Markdown files keep their modes, its files their lock. */
  renamed(from: string, to: string): void {
    this.modes.moved(from, to);
    renameMarks(this.now, from, to);
  }

  /** The same for the root `key`, not shown. */
  renamedAt(key: string, from: string, to: string): void {
    this.modes.moved(from, to, key);
    this.roots.update(key, (marks) => { renameMarks(marks, from, to); });
  }
}

function renameMarks(marks: Marks, from: string, to: string): void {
  for (const p of [...marks.readOnly]) {
    if (within(p, from)) {
      marks.readOnly.delete(p);
      marks.readOnly.add(moved(p, from, to));
    }
  }
}
