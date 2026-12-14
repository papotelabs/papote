// What the file pane (filePane.ts) knows of the open files of each root, apart from the file
// shown: which have unsaved edits, which opened read-only, and how each Markdown or SVG file was
// last drawn (markdown.ts). The root shown has its own in use; the others are kept aside
// (perRoot.ts) until shown again, or forgotten when gone.

import { moved, within } from "./address.ts";
import { ModeMemory } from "./markdown.ts";
import { PerRoot } from "./perRoot.ts";

interface Marks {
  dirty: Set<string>;
  readOnly: Set<string>;
  modes: ModeMemory;
}

const fresh = (): Marks => ({ dirty: new Set<string>(), readOnly: new Set<string>(), modes: new ModeMemory() });

export class PaneMarks {
  private now = fresh();
  private readonly roots = new PerRoot(fresh);

  /** Files whose buffer has unsaved edits, kept in the shell's store. */
  get dirty(): ReadonlySet<string> {
    return this.now.dirty;
  }

  /** Files shown read-only (not UTF-8), so their tabs keep the lock while another is shown. */
  get readOnly(): ReadonlySet<string> {
    return this.now.readOnly;
  }

  get modes(): ModeMemory {
    return this.now.modes;
  }

  /** The tab shows the root `to` instead of `from` (root keys, root.ts). */
  showRoot(from: string, to: string): void {
    this.now = this.roots.swap(from, this.now, to);
  }

  /** The unsaved files of a root not shown. */
  dirtyAt(key: string): ReadonlySet<string> {
    return this.roots.get(key)?.dirty ?? new Set<string>();
  }

  /** A root not shown is gone and keeps no unsaved file: what is known of it goes. */
  forgetRoot(key: string): void {
    this.roots.forget(key);
  }

  /** Marks `path` dirty or not; true when that changed. */
  setDirty(path: string, dirty: boolean): boolean {
    const was = this.now.dirty.has(path);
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
    renameMarks(this.now, from, to);
  }

  /** The same for the root `key`, not shown. */
  renamedAt(key: string, from: string, to: string): void {
    this.roots.update(key, (marks) => { renameMarks(marks, from, to); });
  }
}

function renameMarks(marks: Marks, from: string, to: string): void {
  marks.modes.moved(from, to);
  for (const p of [...marks.readOnly]) {
    if (within(p, from)) {
      marks.readOnly.delete(p);
      marks.readOnly.add(moved(p, from, to));
    }
  }
}
