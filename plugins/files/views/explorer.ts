// The Explorer side of the Files tab (wiki: Files plugin › The tab): a virtual `ui-tree` of the
// workspace folder, each folder listed by the backend when first opened, excluded and
// .gitignored entries dimmed (decision 12), unsaved files marked. Its row menu is the
// owner-named `shell.menu` place `files.tree-row` (decision 9): the shell draws it, with Files'
// own items (Open, New file, New folder, Rename or move, Delete, declared in plugin.json) and any
// other plugin's; Files' items come back to this view as an `action` notice. F2 renames the
// focused row; Delete sends it to the system trash (decisions 8 and 28), which the tab carries
// out (`hooks.delete`: its open files close first, then a toast offers Undo).

import { announce, call, el, insert, remove, send, setProp, setText, text, virtualRows, type ElementNode, type VirtualRows, type MutationRecord, type WireText } from "@papote/plugin/view";
import { isListing } from "../shared/types.ts";
import { dirOf, iconOf, nameOf, within } from "./address.ts";
import type { PathDialog } from "./dialogs.ts";
import { SIDE_TOP } from "./inset.ts";
import type { Strings } from "./strings.ts";
import { FileTree, ancestors, type Row } from "./tree.ts";
import { isObject, reason } from "./util.ts";

/** The `shell.menu` place of a row. */
export const ROW_MENU = "files.tree-row";

/** How long a refusal stays in the tree's note line. */
const NOTE_MS = 8000;

const isMade = (v: unknown): v is { path: string } => isObject(v) && typeof v.path === "string" && v.path !== "";
const isRenamed = (v: unknown): v is { from: string; to: string } => isObject(v) && typeof v.from === "string" && typeof v.to === "string" && v.to !== "";

/** What the Explorer needs from the tab. */
export interface ExplorerHooks {
  strings(): Strings;
  /** Opens a file (a click, Enter, a new file). */
  open(path: string): unknown;
  /** Files with unsaved edits, marked in the tree; a rename of one is refused. */
  dirty(): ReadonlySet<string>;
  /** `from` became `to` on disk. */
  renamed(from: string, to: string): unknown;
  /** Sends `path` (a file or a folder) to the trash: the Delete key. */
  delete(path: string): unknown;
  dialog: PathDialog;
}

/** The Explorer's nodes while it is shown: built afresh each time (see `mount`). */
interface ExplorerUi {
  list: ElementNode<"ui-tree">;
  rows: VirtualRows;
  note: WireText;
  newFile: ElementNode<"ui-icon-button">;
  newFolder: ElementNode<"ui-icon-button">;
}

export class Explorer {
  private readonly tree: FileTree;
  /** Its nodes while shown, `null` while the Search side is: no record is sent then. */
  private ui: ExplorerUi | null = null;
  private noteText = "";
  private noteTimer: ReturnType<typeof setTimeout> | undefined;
  private scrolls = 0;
  /** The row last selected: where New file and New folder put a new entry. */
  private selected: string | null = null;

  private readonly hooks: ExplorerHooks;

  constructor(hooks: ExplorerHooks) {
    this.hooks = hooks;
    this.tree = new FileTree(hooks.strings().compare);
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
        keys: ["F2", "Delete"],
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
        },
      },
    );
    rows.attach(list);
    const newFile = el("ui-icon-button", { icon: "plus", label: s.t("newFile"), size: "small" }, [], { press: () => this.create(false, this.selected) });
    const newFolder = el("ui-icon-button", { icon: "folder", label: s.t("newFolder"), size: "small" }, [], { press: () => this.create(true, this.selected) });
    const note = text(this.noteText);
    this.ui = { list, rows, note, newFile, newFolder };
    // The toolbar and the note pad off the edges; the list runs to them (its rows have their own inset).
    return el("ui-stack", { gap: 1 }, [
      el("ui-stack", { gap: 1, ...SIDE_TOP }, [el("ui-row", { gap: 1 }, [newFile, newFolder]), el("ui-text", { emphasis: "low" }, [note])]),
      list,
    ]);
  }

  /** The tab removed the node `mount` gave: nothing is sent until it is mounted again. */
  unmount(): void {
    this.ui = null;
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
    return el(
      "ui-list-item",
      {
        index,
        key: r.key,
        depth: r.depth,
        label: r.name,
        icon: iconOf(r.key, r.dir),
        menuContext: { path: r.key, dir: r.dir, link: `file:${r.key}` },
        ...(r.dir ? { expandable: true, expanded: r.expanded } : {}),
        ...(r.dim ? { dim: true } : {}),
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
    const ui = this.ui;
    if (!ui) return;
    send(setProp(ui.list, "count", this.tree.rows().length), ...ui.rows.refresh(), ...(note !== undefined ? [setText(ui.note, note)] : []), ...more(ui));
  }

  relabel(): void {
    const s = this.s;
    this.tree.setCompare(s.compare);
    this.draw(undefined, (ui) => [
      setProp(ui.list, "label", s.t("treeLabel")),
      setProp(ui.newFile, "label", s.t("newFile")),
      setProp(ui.newFolder, "label", s.t("newFolder")),
    ]);
  }

  /** Lists a folder into the tree (`""`: the workspace folder). */
  private async listFolder(dir: string): Promise<void> {
    const answer = await call<unknown>("tree.list", { path: dir });
    if (!isListing(answer)) throw new Error("the backend answered something else");
    this.tree.setFolder(dir, answer.entries, answer.more ?? 0);
  }

  /** Opens or closes a folder, listing it the first time. */
  private async setFolderOpen(dir: string, open: boolean): Promise<void> {
    this.tree.setOpen(dir, open);
    if (open && !this.tree.listed(dir)) {
      try {
        await this.listFolder(dir);
      } catch (error) {
        this.tree.setOpen(dir, false);
        this.draw(this.s.t("listFailed", { path: dir, reason: reason(error) }));
        return;
      }
    }
    this.draw();
  }

  /** Lists the workspace folder and shows it; a failure is said above the tree. */
  async load(): Promise<void> {
    try {
      await this.listFolder("");
      this.draw(this.tree.rows().length === 0 ? this.s.t("empty") : "");
    } catch (error) {
      this.draw(this.s.t("listFailed", { path: this.s.t("workspace"), reason: reason(error) }));
    }
  }

  /** Lists again the folders already listed among `dirs`, and redraws. */
  private async refresh(dirs: readonly string[]): Promise<void> {
    for (const dir of new Set(dirs)) {
      if (this.tree.listed(dir)) await this.listFolder(dir).catch(() => undefined);
    }
    this.draw(this.tree.rows().length === 0 ? this.s.t("empty") : "");
  }

  /** Opens the folders above `path` (and `path` itself when `open`), selects its row and scrolls to it. */
  async reveal(path: string, open = false): Promise<void> {
    const dirs = open ? [...ancestors(path), path] : ancestors(path);
    for (const dir of dirs) {
      this.tree.setOpen(dir, true);
      if (!this.tree.listed(dir)) await this.listFolder(dir).catch(() => undefined);
    }
    const index = this.tree.indexOf(path);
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
        const made = await call<unknown>(folder ? "folder.create" : "file.create", { path: value });
        if (!isMade(made)) throw new Error("the backend answered something else");
        await this.refresh(["", ...ancestors(made.path)]);
        await this.reveal(made.path);
        if (!folder) this.hooks.open(made.path);
      },
    });
  }

  /** `path` went to the trash: its folder is listed again, and it is no longer selected. */
  async removed(path: string): Promise<void> {
    if (this.selected !== null && within(this.selected, path)) this.selected = null;
    this.tree.setOpen(path, false);
    await this.refresh([dirOf(path)]);
  }

  /** `path` came back from the trash: listed again and shown. */
  async restored(path: string): Promise<void> {
    await this.refresh(["", ...ancestors(path)]);
    await this.reveal(path);
  }

  /** Says a refusal above the tree and to a screen reader, and clears it from the tree after a while. */
  private refused(message: string): void {
    this.draw(message);
    announce(message, { assertive: true });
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
      this.refused(s.t("unsavedRename", { name: nameOf(unsaved) }));
      return;
    }
    this.hooks.dialog.open({
      title: s.t("renameTitle"),
      label: s.t("pathLabel"),
      value: path,
      confirm: s.t("rename"),
      run: async (value) => {
        const done = await call<unknown>("file.rename", { from: path, to: value });
        if (!isRenamed(done)) throw new Error("the backend answered something else");
        if (this.tree.isOpen(done.from)) {
          this.tree.setOpen(done.from, false);
          this.tree.setOpen(done.to, true);
        }
        await this.refresh([dirOf(done.from), ...ancestors(done.to)]);
        await this.reveal(done.to);
        this.hooks.renamed(done.from, done.to);
      },
    });
  }
}

