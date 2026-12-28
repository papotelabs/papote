// The open files of the Files tab: their tabs (tabList.ts, drawn by editorTabs.ts), and closing
// them (wiki: Files plugin › The tab, the editor tab menu). The current tab is the file in the
// address; this class is told what the address shows (`shown`) and asks the tab to show another
// file (`hooks.show`), which navigates as opening a file does.
//
// Closing: a tab without unsaved edits goes at once (its document was closed when the pane left
// it, or is closed when the pane leaves it now). A tab with unsaved edits is shown first, so its
// editor is there to save or drop the buffer; an auto save that waits or runs is carried out, and
// when it leaves nothing unsaved the tab goes. Else the dialog "Save changes to <name>?" asks:
// Save (closed once saved; a refused save keeps it open), Don't save (the buffer is dropped), or
// Cancel (nothing more is closed). Closing several asks for each unsaved one in turn.

import { moved, nameOf } from "./address.ts";
import type { SaveDialog } from "./dialogs.ts";
import { EditorTabs } from "./editorTabs.ts";
import type { Strings } from "./strings.ts";
import { PerRoot } from "./perRoot.ts";
import { TabList, renameKept, type TabsKept } from "./tabList.ts";
import type { ViewMemory } from "./viewState.ts";

/**
 * What closing needs of the file pane (filePane.ts). Each act names its file and does nothing when
 * the pane shows another: the strip may say a tab is current while the pane still waits for the
 * save of the file before it.
 */
export interface ClosingPane {
  dirty: ReadonlySet<string>;
  isReadOnly(path: string): boolean;
  /** The file the pane shows. */
  current(): string | null;
  /** Saves `path`, the file shown; true once on disk, false when refused or failed. */
  saveNow(path: string): Promise<boolean>;
  /** Carries out the save of `path`, the file shown, that waits or runs, to its end (the going's cap does not hold); true when no unsaved edit is left. */
  flushed(path: string): Promise<boolean>;
  /** While `ask` asks about the unsaved edits of the file shown, no auto save of it starts. */
  asking<T>(ask: () => Promise<T>): Promise<T>;
  /** Drops the unsaved edits of `path`, the file shown; its tab closes next. */
  discard(path: string): void;
}

export interface OpenFilesHooks {
  strings(): Strings;
  pane: ClosingPane;
  dialog: SaveDialog;
  /** Where each open file was looked at: forgotten when its tab closes. */
  views: ViewMemory;
  /** Shows `path` (null: none) as the current file, in the address too (`replace`: no new entry). */
  show(path: string | null, replace: boolean): Promise<void>;
}

export class OpenFiles {
  readonly tabs = new TabList();
  readonly strip: EditorTabs;
  private readonly hooks: OpenFilesHooks;
  /** A close in progress: another waits for it, so two dialogs never overlap. */
  private closing: Promise<void> = Promise.resolve();
  /** The tabs of the roots not shown, by root key (root.ts). */
  private readonly roots = new PerRoot<TabsKept>(() => ({ paths: [], current: null }));
  /** Counts the roots shown: a close started at another root stops after its next wait. */
  private root = 0;

  constructor(hooks: OpenFilesHooks) {
    this.hooks = hooks;
    this.strip = new EditorTabs(this.tabs, {
      strings: hooks.strings,
      dirty: (path) => hooks.pane.dirty.has(path),
      readOnly: (path) => hooks.pane.isReadOnly(path),
      select: (path) => void this.select(path),
      close: (path) => void this.close([path]),
    });
  }

  /** The address shows `path` (null: no file): its tab opens, or becomes current. */
  shown(path: string | null): void {
    if (path === null) this.tabs.setCurrent(null);
    else this.tabs.open(path);
    this.strip.sync();
  }

  /** `path` turned out to be a folder: it has no tab. */
  notAFile(path: string): void {
    this.tabs.close(path);
    this.hooks.views.forget(path);
    this.tabs.setCurrent(null);
    this.strip.sync();
  }

  /**
   * The tab shows the root `to` instead of `from` (root keys, root.ts): the strip shows its tabs,
   * as they were. A close in progress stops: its dialog is cancelled, and it changes nothing of `to`.
   */
  showRoot(from: string, to: string): void {
    this.root += 1;
    this.hooks.dialog.cancel();
    this.tabs.restore(this.roots.swap(from, this.tabs.keep(), to));
    this.strip.sync();
  }

  /**
   * The root `key`, not shown, is gone: its tabs without unsaved edits (`dirty`) are dropped, the
   * others kept in memory, never shown in another root. Answers how many are kept.
   */
  dropClean(key: string, dirty: ReadonlySet<string>): number {
    const paths = this.roots.get(key)?.paths.filter((p) => dirty.has(p)) ?? [];
    if (paths.length === 0) this.roots.forget(key);
    else this.roots.set(key, { paths, current: null });
    return paths.length;
  }

  /** A file or folder of the root `key`, not shown, was renamed or moved: its kept tabs follow. */
  renamedAt(key: string, from: string, to: string): void {
    const kept = this.roots.get(key);
    if (kept !== undefined) this.roots.set(key, renameKept(kept, from, to));
  }

  /** A mark changed (unsaved, read-only). */
  marks(): void {
    this.strip.sync();
  }

  renamed(from: string, to: string): void {
    this.tabs.renamed(from, to);
    this.hooks.views.renamed(from, to);
    this.strip.renamed((p) => moved(p, from, to));
    this.strip.sync();
  }

  /** The current file, then the next or previous tab (`step` 1 or -1), round the end. */
  async cycle(step: 1 | -1): Promise<void> {
    const all = this.tabs.paths;
    const now = this.tabs.current;
    if (all.length === 0) return;
    let i = 0;
    if (now !== null) i = all.indexOf(now);
    else if (step === 1) i = -1;
    const next = all[(i + step + all.length) % all.length];
    if (next !== undefined) await this.select(next);
  }

  async select(path: string): Promise<void> {
    if (path !== this.tabs.current && this.tabs.has(path)) await this.hooks.show(path, false);
  }

  /** Closes the tabs of `paths` (asking for unsaved ones); `keep` is current after, when still open. */
  close(paths: readonly string[], keep?: string): Promise<void> {
    const run = this.closing.then(() => this.closeNow(paths, keep));
    this.closing = run.catch(() => undefined);
    return run;
  }

  /** Saves `path`'s edits, once the pane shows it: its tab may be current before the pane left the file before. */
  async save(path: string): Promise<void> {
    const pane = this.hooks.pane;
    if (!pane.dirty.has(path)) return;
    if (pane.current() !== path) await this.hooks.show(path, path === this.tabs.current);
    await pane.saveNow(path);
  }

  private async closeNow(paths: readonly string[], keep?: string): Promise<void> {
    const root = this.root;
    const before = this.tabs.current;
    const going = paths.filter((p) => this.tabs.has(p));
    for (const path of going) {
      if (this.hooks.pane.dirty.has(path) && !(await this.settle(path, root))) {
        // Another root is shown now: its tabs are not these.
        if (this.root !== root) return;
        // Cancelled, or the save was refused: back to the file shown before, when it stays open.
        if (before !== null && before !== this.tabs.current && this.tabs.has(before)) await this.hooks.show(before, true);
        return;
      }
    }
    const shownNow = this.tabs.current;
    for (const path of going) {
      this.tabs.close(path);
      this.hooks.views.forget(path);
    }
    const stays = [keep, before].find((p) => p !== undefined && p !== null && this.tabs.has(p));
    if (stays !== undefined) this.tabs.setCurrent(stays);
    this.strip.sync();
    if (this.tabs.current !== shownNow) await this.hooks.show(this.tabs.current, true);
  }

  /**
   * Shows `path`, asks about its unsaved edits, and saves or drops them; false to stop closing,
   * as when the tab shows another root than `root` after a wait. An auto save that waits or runs
   * goes first, to its end: when it leaves nothing unsaved, nothing is asked, and nothing is asked
   * while a write still runs. No auto save starts while the dialog asks.
   */
  private async settle(path: string, root: number): Promise<boolean> {
    const pane = this.hooks.pane;
    // The file is asked about in its own editor, under its own tab. One may be there without the
    // other: its tab is current before the pane left the file before it, and the pane still shows
    // it, waiting for its save, when another tab was picked. Showing it again drops that going.
    const here = () => this.root === root && this.tabs.current === path && pane.current() === path;
    if (pane.current() !== path || this.tabs.current !== path) await this.hooks.show(path, true);
    if (!here()) return false;
    if (await pane.flushed(path)) return here();
    if (!here()) return false;
    const choice = await pane.asking(() => this.hooks.dialog.ask(nameOf(path)));
    if (choice === "cancel" || !here()) return false;
    if (choice === "discard") {
      pane.discard(path);
      return true;
    }
    return (await pane.saveNow(path)) && this.root === root;
  }
}
