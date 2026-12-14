// The Explorer side of the Files tab (wiki: Files plugin › The tab): a virtual `ui-tree` of the
// workspace folder, each folder listed by the backend when first opened, excluded and
// .gitignored entries dimmed (decision 12), unsaved files marked. Its row menu is the
// owner-named `shell.menu` place `files.tree-row` (decision 9): the shell draws it, with Files'
// own items (Open, New file, New folder, Copy, Paste, Copy name, Copy path, Rename or move,
// Delete, declared in plugin.json) and any other plugin's; Files' items come back to this view as
// an `action` notice, except Copy name and Copy path, which the shell copies from the row's facts.
// F2 renames the focused row; Delete sends it to the system trash (decisions 8 and 28), which the
// tab carries out (`hooks.delete`: its open files close first, then a toast offers Undo). Ctrl C
// takes the row for Paste (Files' own clipboard) and Ctrl V puts a copy of it in the row's folder.

import { announce, el, insert, remove, send, setProp, virtualRows, watchPaths, type ElementNode, type VirtualRows, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import { isListing, isMade, isRenamed } from "../shared/types.ts";
import { dirOf, iconOf, nameOf, within } from "./address.ts";
import { Decorations, rowLook } from "./decorations.ts";
import type { PathDialog } from "./dialogs.ts";
import type { Strings } from "./strings.ts";
import { FileTree, ancestors, type Row } from "./tree.ts";
import { PerRoot } from "./perRoot.ts";
import { call, callAt, fromWatch, rootKey, slugOf, watchPath, worktree } from "./root.ts";
import { TreeWatch } from "./treeWatch.ts";
import { fileMenuContext } from "./headMenu.ts";
import { reason } from "./util.ts";

/** The `shell.menu` place of a row. */
export const ROW_MENU = "files.tree-row";

/** How long a refusal stays in the tree's note line. */
const NOTE_MS = 8000;

/** What the Explorer needs from the tab. */
export interface ExplorerHooks {
  strings(): Strings;
  /** Opens a file (a click, Enter, a new file). */
  open(path: string): unknown;
  /** Files with unsaved edits, marked in the tree; a rename of one is refused. */
  dirty(): ReadonlySet<string>;
  /** `from` became `to` on disk. */
  renamed(from: string, to: string): unknown;
  /** `from` became `to` on disk in the root `key`, which is not the one shown now (root.ts): its saved tabs, marks and places follow. */
  renamedAt(key: string, from: string, to: string): unknown;
  /** Sends `path` (a file or a folder) to the trash: the Delete key. */
  delete(path: string): unknown;
  dialog: PathDialog;
}

/** The Explorer's nodes while it is shown: built afresh each time (see `mount`). */
interface ExplorerUi {
  list: ElementNode<"ui-tree">;
  rows: VirtualRows;
  /** The side's header: its title, the note as its meta line, and its toolbar. */
  header: ElementNode<"ui-page-header">;
  toolbar: ElementNode<"ui-page-toolbar">;
}

export class Explorer {
  private tree: FileTree;
  /** The trees of the roots not shown, by root key (root.ts): their open folders come back with them. */
  private readonly trees = new PerRoot(() => new FileTree(this.s.compare));
  /** Each tree's root (a slug, null for the main checkout), once known: the root shown before any switch. */
  private readonly slugs = new WeakMap<FileTree, string | null>();
  /** Its nodes while shown, `null` while the Search side is: no record is sent then. */
  private ui: ExplorerUi | null = null;
  private noteText = "";
  private noteTimer: ReturnType<typeof setTimeout> | undefined;
  private scrolls = 0;
  /** The row last selected: where New file and New folder put a new entry. */
  private selected: string | null = null;
  /** The file or folder Copy took, for Paste (Files' own clipboard, never the system's). */
  private clip: string | null = null;

  private readonly hooks: ExplorerHooks;

  constructor(hooks: ExplorerHooks) {
    this.hooks = hooks;
    this.tree = new FileTree(hooks.strings().compare);
    this.decorations = new Decorations({ changed: () => { this.draw(); } });
    this.watch = new TreeWatch({
      // A watch names paths from the workspace folder: the root's are prefixed, and what it reports is taken back to the root.
      watch: (paths, onChange) => watchPaths("tree", paths.map(watchPath), (changed) => { onChange(changed.map(fromWatch).filter((p): p is string => p !== null)); }),
      changed: (dirs) => void this.refresh(dirs),
      schedule: (fn, ms) => setTimeout(fn, ms),
      cancel: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
    });
  }

  /** Papote's watch on the open folders (treeWatch.ts): a change lists the folder again. */
  private readonly watch: TreeWatch;

  /** The folders whose rows show: the workspace folder, and each listed folder open under open folders. */
  private openFolders(): string[] {
    const t = this.tree;
    return t.listedFolders().filter((d) => d === "" || (t.isOpen(d) && ancestors(d).every((a) => t.isOpen(a))));
  }

  /** The workspace folder was listed once: the view is initialised, and the decorations may be asked. */
  private loaded = false;

  /** What other plugins say of the rows (git's letters and colours); asked while the Explorer is shown. */
  private readonly decorations: Decorations;

  /** Something changed on disk or was saved: the decorations are asked again now. */
  refreshDecorations(): void {
    this.decorations.refresh();
  }

  /**
   * The Explorer's node, built from what it holds now, to insert in the tab. A node removed from
   * the tree cannot be inserted again: the SDK drops its handlers on `remove`, and the node
   * carries the props and children it was built with, so each showing builds a new one.
   */
  mount(): ElementNode<"ui-stack"> {
    const s = this.s;
    const index = this.selected === null ? -1 : this.tree.indexOf(this.selected);
    const rows = virtualRows({ insert, remove }, () => this.tree.rows().length, (i) => this.rowNode(i), { margin: 20 });
    const list = el(
      "ui-tree",
      {
        count: this.tree.rows().length,
        label: s.t("treeLabel"),
        density: "compact",
        typeahead: true,
        menu: ROW_MENU,
        keys: ["F2", "Delete", "Mod+C", "Mod+V"],
        ...(this.selected !== null && index >= 0
          ? { selected: [this.selected], focusKey: this.selected, scrollTo: { index, align: "nearest" as const, seq: ++this.scrolls } }
          : {}),
      },
      [],
      {
        range: ({ from, to }) => send(...rows.range(from, to)),
        toggle: ({ key, expanded }) => void this.setFolderOpen(key, expanded),
        // A click, the arrows, Home, End, the page keys, type-ahead and a right-click only select,
        // as in every list. Enter and a double-click (`activate`) open a file, or open or close a
        // folder; its chevron opens or closes it on one click (`toggle`).
        select: ({ key }) => {
          this.selected = this.isEntry(key) ? key : null;
        },
        activate: ({ key }) => {
          const r = this.rowOf(key);
          if (r?.dir) void this.setFolderOpen(key, !r.expanded);
          else if (this.isFile(key)) this.hooks.open(key);
        },
        key: ({ name, key }) => {
          if (key === undefined || !this.isEntry(key)) return;
          if (name === "F2") this.rename(key);
          else if (name === "Delete") this.hooks.delete(key);
          else if (name === "Mod+C") this.copy(key);
          else if (name === "Mod+V") void this.paste(key);
        },
      },
    );
    rows.attach(list);
    const toolbar = el("ui-page-toolbar", { label: s.t("explorerActions"), overflowLabel: s.t("moreActions"), items: this.items() }, [], {
      press: ({ key }) => {
        if (key === "new-file") this.create(false, this.selected);
        else if (key === "new-folder") this.create(true, this.selected);
        else if (key === "refresh") void this.refreshAll();
      },
    });
    const meta = this.noteText || null;
    const header = el("ui-page-header", { title: s.t("explorerTitle"), icon: "folder", ...(meta === null ? {} : { meta }) }, [toolbar]);
    this.ui = { list, rows, header, toolbar };
    this.decorations.start();
    if (this.loaded) this.decorations.refresh();
    // The header pads itself; the list runs to the edges (its rows have their own inset).
    return el("ui-stack", { gap: 0 }, [header, list]);
  }

  /** The header's actions: New file, New folder, Refresh. */
  private items(): ToolbarItem[] {
    const s = this.s;
    return [
      { key: "new-file", label: s.t("newFile"), icon: "plus", iconOnly: true, show: "auto" },
      { key: "new-folder", label: s.t("newFolder"), icon: "folder-plus", iconOnly: true, show: "auto" },
      { key: "refresh", label: s.t("refreshTree"), icon: "refresh-cw", iconOnly: true },
    ];
  }

  /** The tab removed the node `mount` gave: nothing is sent until it is mounted again. */
  unmount(): void {
    this.ui = null;
    this.decorations.stop();
  }

  private get s(): Strings {
    return this.hooks.strings();
  }

  private rowOf(key: string): Row | undefined {
    return this.tree.rows().find((row) => row.key === key);
  }

  /** Whether `key` is a file's or a folder's row (not a "more" row). */
  private isEntry(key: string): boolean {
    const r = this.rowOf(key);
    return r !== undefined && r.more === undefined;
  }

  private isFile(key: string): boolean {
    const r = this.rowOf(key);
    return r !== undefined && !r.dir && r.more === undefined;
  }

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    const r: Row | undefined = this.tree.rows()[index];
    if (!r) return null;
    const s = this.s;
    if (r.more !== undefined) return el("ui-list-item", { index, key: r.key, depth: r.depth, label: s.plural("more", r.more), dim: true });
    const unsaved = !r.dir && this.hooks.dirty().has(r.key);
    const look = rowLook(this.decorations.map, this.decorations.rolled, r.key, r.dir, s.t("containsChanges"));
    return el(
      "ui-list-item",
      {
        index,
        key: r.key,
        depth: r.depth,
        label: r.name,
        icon: iconOf(r.key, r.dir),
        menuContext: { ...fileMenuContext(r.key), name: r.name, dir: r.dir, paste: this.clip !== null },
        ...(r.dir ? { expandable: true, expanded: r.expanded } : {}),
        ...(r.dim ? { dim: true } : {}),
        ...look,
      },
      unsaved ? [el("ui-badge", { tone: "warning" }, [s.t("unsaved")])] : [],
    );
  }

  /**
   * The rows changed: the count and the rows in view, the note when given, and `more` of the
   * shown nodes, in one batch. The model keeps them while the Explorer is not shown.
   */
  draw(note?: string, more: (ui: ExplorerUi) => MutationRecord[] = () => []): void {
    if (note !== undefined) this.noteText = note;
    // Every change of the open folders ends in a draw: the watch follows them (nothing is asked when they are the same).
    if (this.loaded) this.watch.update(this.openFolders());
    const ui = this.ui;
    if (!ui) return;
    send(setProp(ui.list, "count", this.tree.rows().length), ...ui.rows.refresh(), ...(note !== undefined ? [setProp(ui.header, "meta", note || null)] : []), ...more(ui));
  }

  relabel(): void {
    const s = this.s;
    this.tree.setCompare(s.compare);
    this.draw(undefined, (ui) => [
      setProp(ui.list, "label", s.t("treeLabel")),
      setProp(ui.header, "title", s.t("explorerTitle")),
      setProp(ui.toolbar, "label", s.t("explorerActions")),
      setProp(ui.toolbar, "overflowLabel", s.t("moreActions")),
      setProp(ui.toolbar, "items", this.items()),
    ]);
  }

  /** Lists a folder (`""`: the root) into `tree`, at the root of that tree whichever is shown. */
  private async listFolder(dir: string, tree: FileTree): Promise<void> {
    const at = this.slugs.has(tree) ? (this.slugs.get(tree) ?? null) : worktree();
    const answer = await callAt<unknown>(at, "tree.list", { path: dir });
    if (!isListing(answer)) throw new Error("the backend answered something else");
    tree.setFolder(dir, answer.entries, answer.more ?? 0);
  }

  /** Whether the tab shows another root than `tree`'s now: what was asked there draws nothing. */
  private left = (tree: FileTree): boolean => tree !== this.tree;

  /** Opens or closes a folder, listing it the first time. */
  private async setFolderOpen(dir: string, open: boolean): Promise<void> {
    const tree = this.tree;
    tree.setOpen(dir, open);
    if (open && !tree.listed(dir)) {
      try {
        await this.listFolder(dir, tree);
      } catch (error) {
        tree.setOpen(dir, false);
        if (!this.left(tree)) this.draw(this.s.t("listFailed", { path: dir, reason: reason(error) }));
        return;
      }
    }
    if (!this.left(tree)) this.draw();
  }

  /** Lists the workspace folder and shows it; a failure is said above the tree. */
  async load(): Promise<void> {
    this.loaded = true;
    this.decorations.refresh();
    const tree = this.tree;
    try {
      await this.listFolder("", tree);
      if (!this.left(tree)) this.draw(tree.rows().length === 0 ? this.s.t("empty") : "");
    } catch (error) {
      if (!this.left(tree)) this.draw(this.s.t("listFailed", { path: this.s.t("workspace"), reason: reason(error) }));
    }
  }

  /**
   * The tab shows another root (`from` and `to` are root keys, root.ts): the tree of `to` comes
   * back with the folders it had open, listed again, or is listed afresh; Paste forgets its item,
   * which was meant for the other root. The watch follows the new root's folders.
   */
  async showRoot(from: string, to: string): Promise<void> {
    this.slugs.set(this.tree, slugOf(from));
    this.tree = this.trees.swap(from, this.tree, to);
    this.slugs.set(this.tree, slugOf(to));
    this.clip = null;
    this.selected = null;
    this.watch.reset();
    if (this.tree.listed("")) await this.refresh(this.tree.listedFolders());
    else await this.load();
  }

  /** Forgets the tree of a root that is gone. */
  forgetRoot(key: string): void {
    this.trees.forget(key);
  }

  /** Lists again the folders already listed among `dirs`, outermost first, and redraws. */
  private async refresh(dirs: readonly string[]): Promise<void> {
    const depth = (dir: string) => (dir === "" ? 0 : dir.split("/").length);
    const tree = this.tree;
    for (const dir of [...new Set(dirs)].sort((a, b) => depth(a) - depth(b))) {
      if (!tree.listed(dir)) continue;
      // Gone from its parent's new listing (deleted or moved on disk): forgotten and closed.
      if (!tree.inParent(dir)) {
        tree.forget(dir);
        tree.setOpen(dir, false);
        continue;
      }
      // A folder that cannot be listed again keeps its rows; the reason goes to the log.
      await this.listFolder(dir, tree).catch((error: unknown) => { console.warn(`files: could not list ${dir || "."} again: ${reason(error)}`); });
      if (this.left(tree)) return;
    }
    this.draw(tree.rows().length === 0 ? this.s.t("empty") : "");
    this.decorations.refresh();
  }

  /** A refresh is running: a second press waits for nothing and starts nothing. */
  private refreshing = false;

  /**
   * The Refresh button: every folder listed so far is listed again, outermost first, so a folder
   * gone from its parent is forgotten (and closed) rather than asked; then the decorations.
   */
  async refreshAll(): Promise<void> {
    if (this.refreshing || !this.loaded) return;
    this.refreshing = true;
    const s = this.s;
    const tree = this.tree;
    try {
      for (const dir of tree.listedFolders()) {
        if (!tree.inParent(dir)) {
          tree.forget(dir);
          tree.setOpen(dir, false);
          continue;
        }
        try {
          await this.listFolder(dir, tree);
        } catch (error) {
          if (this.left(tree)) return;
          if (dir === "") {
            this.note(s.t("listFailed", { path: s.t("workspace"), reason: reason(error) }), true);
            return;
          }
          // Gone between its parent's listing and its own, or unreadable now: closed, asked again when opened.
          tree.forget(dir);
          tree.setOpen(dir, false);
        }
        if (this.left(tree)) return;
      }
      if (this.selected !== null && !tree.rows().some((r) => r.key === this.selected)) this.selected = null;
      this.draw(tree.rows().length === 0 ? s.t("empty") : "");
      announce(s.t("treeRefreshed"));
    } finally {
      this.refreshing = false;
    }
    this.decorations.refresh();
  }

  /** Opens the folders above `path` (and `path` itself when `open`), selects its row and scrolls to it. */
  async reveal(path: string, open = false): Promise<void> {
    const dirs = open ? [...ancestors(path), path] : ancestors(path);
    const tree = this.tree;
    for (const dir of dirs) {
      tree.setOpen(dir, true);
      if (!tree.listed(dir)) await this.listFolder(dir, tree).catch(() => undefined);
      if (this.left(tree)) return;
    }
    const index = tree.indexOf(path);
    this.selected = index < 0 ? null : path;
    this.draw(undefined, (ui) => [
      setProp(ui.list, "selected", index < 0 ? [] : [path]),
      ...(index < 0 ? [] : [setProp(ui.list, "focusKey", path), setProp(ui.list, "scrollTo", { index, align: "nearest" as const, seq: ++this.scrolls })]),
    ]);
  }

  /** The folder a new entry goes in, from the row `at`: the folder itself, or the file's folder. */
  private folderAt(at: string | null): string {
    if (at === null) return "";
    const r = this.rowOf(at);
    return r?.dir ? at : dirOf(at);
  }

  /** New file or New folder, in the folder of row `at`: asks the name, makes it, shows it. */
  create(folder: boolean, at: string | null): void {
    const s = this.s;
    const base = this.folderAt(at);
    this.hooks.dialog.open({
      title: s.t(folder ? "newFolderTitle" : "newFileTitle"),
      label: s.t("pathLabel"),
      value: base === "" ? "" : `${base}/`,
      confirm: s.t("create"),
      run: async (value) => {
        const tree = this.tree;
        const made = await call<unknown>(folder ? "folder.create" : "file.create", { path: value });
        if (this.left(tree)) return;
        if (!isMade(made)) throw new Error("the backend answered something else");
        await this.refresh(["", ...ancestors(made.path)]);
        if (this.left(tree)) return;
        await this.reveal(made.path);
        if (!folder) this.hooks.open(made.path);
      },
    });
  }

  /** Copy: `path` is taken for a later Paste; the rows' menus now offer Paste. */
  copy(path: string): void {
    this.clip = path;
    this.note(this.s.t("copied", { name: nameOf(path) }), false);
  }

  /** Paste: a copy of what Copy took goes in the folder of row `at` (`""`: the workspace folder), and is shown. */
  async paste(at: string): Promise<void> {
    const from = this.clip;
    if (from === null) return;
    const into = at === "" ? "" : this.folderAt(at);
    const tree = this.tree;
    try {
      const made = await call<unknown>("file.copy", { from, into });
      if (this.left(tree)) return;
      if (!isMade(made)) throw new Error("the backend answered something else");
      await this.refresh(["", ...ancestors(made.path)]);
      await this.reveal(made.path);
    } catch (error) {
      this.note(this.s.t("pasteFailed", { name: nameOf(from), reason: reason(error) }), true);
    }
  }

  /** `path` went to the trash: its folder is listed again, and it is no longer selected. */
  async removed(path: string): Promise<void> {
    if (this.clip !== null && within(this.clip, path)) this.clip = null;
    if (this.selected !== null && within(this.selected, path)) this.selected = null;
    this.tree.setOpen(path, false);
    await this.refresh([dirOf(path)]);
  }

  /** `path` came back from the trash: listed again and shown. */
  async restored(path: string): Promise<void> {
    await this.refresh(["", ...ancestors(path)]);
    await this.reveal(path);
  }

  /** Says `message` above the tree and to a screen reader (`assertive`: a refusal, at once), for NOTE_MS. */
  private note(message: string, assertive: boolean): void {
    this.draw(message);
    announce(message, assertive ? { assertive: true } : undefined);
    clearTimeout(this.noteTimer);
    this.noteTimer = setTimeout(() => {
      if (this.noteText === message) this.draw("");
    }, NOTE_MS);
  }

  /** Rename or move `path`: asks the new path; refused while it holds unsaved edits. */
  rename(path: string): void {
    const s = this.s;
    const unsaved = [...this.hooks.dirty()].find((d) => within(d, path));
    if (unsaved !== undefined) {
      this.note(s.t("unsavedRename", { name: nameOf(unsaved) }), true);
      return;
    }
    this.hooks.dialog.open({
      title: s.t("renameTitle"),
      label: s.t("pathLabel"),
      value: path,
      confirm: s.t("rename"),
      run: async (value) => {
        const tree = this.tree;
        const key = rootKey();
        const done = await call<unknown>("file.rename", { from: path, to: value });
        if (!isRenamed(done)) throw new Error("the backend answered something else");
        // Another root is shown now: its rows and clipboard are not these, but the saved tabs, marks
        // and places of the root renamed in follow (never the root shown's).
        if (this.left(tree)) {
          this.hooks.renamedAt(key, done.from, done.to);
          return;
        }
        if (this.clip !== null && within(this.clip, done.from)) this.clip = done.to + this.clip.slice(done.from.length);
        if (tree.isOpen(done.from)) {
          tree.setOpen(done.from, false);
          tree.setOpen(done.to, true);
        }
        this.hooks.renamed(done.from, done.to);
        await this.refresh([dirOf(done.from), ...ancestors(done.to)]);
        await this.reveal(done.to);
      },
    });
  }
}

