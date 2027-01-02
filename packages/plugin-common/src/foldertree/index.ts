// The pane lent to a tab's rail (`bar: tab:<tab>`) that lists what the tab holds as a folder tree:
// the folders open and close, the open item is marked, a filter or a search field and a New link sit
// above it. The plugin gives what differs (its items, its words, what it shows instead of the tree
// while nothing is read or a search is shown); this keeps the tree, its footer and the one virtual
// `ui-tree` updated where it stands, so it keeps its focus and scroll. A pane does not know its
// workspace's address, so every way into the tab is a link the shell opens in the pane's workspace.

import {
  ROOT_ID,
  TreeRows,
  type Outcome,
  type ReadTeller,
  type RetryAction,
  countFolderItems,
  el,
  folderItems,
  insert,
  navigate,
  remove,
  send,
  setProp,
  setText,
  text,
  virtualRows,
  type ElementNode,
  keptState,
  type FolderNode,
  type FolderRow,
  type KeptField,
  type MutationRecord,
  type TreeItem,
  type TreeRow,
  type VirtualRows,
  type WireText,
} from "@papote/plugin/view";
import { Localized, type Bound } from "../localized/index.ts";

/** The tree's row keys: All, a folder by path (`FOLDER_KEY` + path), an item by its prefix and id. */
const ALL_KEY = "all";
const FOLDER_KEY = "folder:";

/** What a row of the tree draws, besides its key, depth and state. */
export interface RowValue {
  label: string;
  icon: string;
  /** Items under it: All and the folders. */
  count?: number;
  /** The facts of the place a right-click on the row opens; the rows with none open nothing. */
  menuContext?: Record<string, unknown>;
}

/** What the pane is wired to in its plugin. */
export interface FolderTreeLinks {
  /** The prefix of an item row's key (`page:`); the key is the prefix and the item's id. */
  itemKey: string;
  /** The place a right-click on a row opens. */
  menu: string;
  /** Tells in a toast when the listing cannot be read. */
  listRead: ReadTeller;
  /** Where All goes, and where an item does. */
  allHref: string;
  itemHref(id: string): string;
}

/** What the tree shows, once the plugin has what it lists. */
export interface TreeFacts {
  roots: TreeItem<RowValue>[];
  footer: string;
}

/** The row the plugin marks for `folder`: All at the top level, else the folder. */
export function folderKeyOf(folder: string): string {
  return folder === "" ? ALL_KEY : FOLDER_KEY + folder;
}

/** The open folders kept at most, and the longest path kept. */
export const KEPT_FOLDERS = 200;
const FOLDER_CHARS = 400;

/** The open folders as kept (their paths), or undefined for anything else. */
export function readOpenFolders(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const paths = value.filter((p): p is string => typeof p === "string" && p !== "" && p.length <= FOLDER_CHARS);
  return [...new Set(paths)].slice(0, KEPT_FOLDERS);
}

let openKept: KeptField<string[]> | null = null;

/**
 * The pane's open folders in the view's kept state (`pane.folders`; the plugin's views share its
 * store, each plugin its own), declared once per view when the first pane is made.
 */
function openFoldersField(): KeptField<string[]> {
  openKept ??= keptState().field<string[]>("pane.folders", [], readOpenFolders);
  return openKept;
}

/** The words the pane reads itself: the locale, and what it says when the listing is not read. */
export interface PaneWords {
  readonly locale: string;
  t(key: "loadFailed", vars: { reason: string }): string;
}

/** `L` is what the backend lists: the pane keeps the last listing it read. */
export abstract class FolderTreePane<W extends PaneWords, B extends { list(): Promise<Outcome<L>> }, L> extends Localized<W, B> {
  protected listing: L | null = null;
  /** Whether the last read of the listing failed: with no listing, its place says so. */
  protected unread = false;
  /** Which folders are open (by row key), and the nodes it flattens: set by `showing`. */
  private readonly tree = new TreeRows<RowValue>(() => this.roots);
  private roots: TreeItem<RowValue>[] = [];
  private readonly links: FolderTreeLinks;
  private root: ElementNode<"ui-stack"> | null = null;
  private body: ElementNode<"ui-stack"> | null = null;
  /** The tree's visible rows, and its nodes while the body shows it. */
  private rows: TreeRow<RowValue>[] = [];
  private treeUi: { list: ElementNode<"ui-tree">; rows: VirtualRows; footer: WireText } | null = null;
  /** The folders open, by path, as the tree has them: what is kept when the person opens or closes one. */
  private readonly opened = new Set<string>();
  private readonly folders: KeptField<string[]>;
  /** The read of what the view kept, once asked; `restored` once taken back. */
  private keptRead: Promise<void> | null = null;
  private restored = false;

  protected constructor(locale: string, bind: (locale: string) => Bound<W, B>, links: FolderTreeLinks) {
    super(locale, bind);
    this.links = links;
    this.folders = openFoldersField();
  }

  /**
   * Reads what the view kept (`keptState()`: every value the view's modules declared), once, and
   * takes it back: the open folders, then the plugin's own (`restore`). Never rejects. The pane is
   * first drawn once this ends; a plugin's `load` awaits it before it uses what it kept.
   */
  protected kept(): Promise<void> {
    this.keptRead ??= keptState().load().then(() => {
      for (const path of this.folders.get()) this.markOpen(path, true);
      this.restore();
      this.restored = true;
    });
    return this.keptRead;
  }

  /** Takes back what the plugin's pane kept of its own (its search, its filter), once read, before the first draw. */
  protected restore(): void {
    // Nothing by default.
  }

  /** Opens or closes the folder `path` in the tree. */
  private markOpen(path: string, open: boolean): void {
    this.tree.setOpen(FOLDER_KEY + path, open);
    if (open) this.opened.add(path);
    else this.opened.delete(path);
  }

  /** The search or filter field and the New link, above the body. */
  protected abstract head(): ElementNode;
  /** What the tree shows, or null when the body shows something else (`instead`). */
  protected abstract treeFacts(): TreeFacts | null;
  /** What the body shows while there is no tree: not read yet, not read, no folder, found items. */
  protected abstract instead(): ElementNode[];
  /** The row to mark: the item the work area shows, or the folder listed there. */
  protected abstract selectedKey(): string | null;
  /** The tree's label for a screen reader. */
  protected abstract treeLabel(): string;

  /** The folders down to `folder` open, so the row to mark is visible. */
  protected openDownTo(folder: string): void {
    const names = folder === "" ? [] : folder.split("/");
    names.forEach((_, i) => this.markOpen(names.slice(0, i + 1).join("/"), true));
  }

  /**
   * The roots of the tree: All with its count, then the folders (their content listed while open)
   * and the items. `itemRow` gives an item's key (from `itemKey`) and what it draws; `folderContext`,
   * the facts of the place a right-click on a folder opens, when it opens one.
   */
  protected rootsOf<T>(
    root: FolderNode<T>,
    all: { label: string; count: number },
    itemRow: (item: T) => FolderRow<RowValue>,
    folderContext?: (path: string) => Record<string, unknown>,
  ): TreeItem<RowValue>[] {
    return [
      { key: ALL_KEY, value: { label: all.label, icon: "library", count: all.count } },
      ...folderItems<T, RowValue>(
        root,
        (sub) => {
          const key = FOLDER_KEY + sub.path;
          const value: RowValue = { label: sub.name, icon: this.tree.isOpen(key) ? "folder-open" : "folder", count: countFolderItems(sub) };
          return { key, value: folderContext ? { ...value, menuContext: folderContext(sub.path) } : value };
        },
        itemRow,
      ),
    ];
  }

  /** Reads the listing, keeping the one read before when it fails. `asked`: by the person (Retry), so a failure is told even when it is the same as the last. */
  protected async readListing(asked: boolean, retry: RetryAction): Promise<void> {
    const listed = await this.backend.list();
    if (listed.ok) this.listing = listed.value;
    this.unread = !listed.ok;
    this.links.listRead.end(listed.ok ? null : this.w.t("loadFailed", { reason: listed.reason }), asked, retry);
  }

  /** Takes the words of `locale` and draws the pane again from the top. */
  setLocale(locale: string): void {
    this.rebind(locale);
    this.mount();
  }

  /** Draws the pane from the top, once what the view kept is taken back (`kept`). */
  mount(): void {
    if (this.restored) this.mountNow();
    else void this.kept().then(() => { this.mountNow(); });
  }

  private mountNow(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.treeUi = null;
    this.body = el("ui-stack", { gap: 1 }, this.draw());
    this.root = el("ui-stack", { gap: 2, pad: 2 }, [this.head(), this.body]);
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
  }

  render(): void {
    if (!this.root || !this.body) return;
    // The tree shown already is updated where it stands, so it keeps its focus and scroll.
    const ui = this.treeUi;
    const facts = this.showing();
    if (ui !== null && facts !== null) {
      this.rows = facts.rows;
      const selected = this.selectedKey();
      send(setProp(ui.list, "count", this.rows.length), setProp(ui.list, "selected", selected === null ? [] : [selected]), ...ui.rows.refresh(), setText(ui.footer, facts.footer));
      return;
    }
    this.treeUi = null;
    this.body = el("ui-stack", { gap: 1 }, this.draw());
    send(remove(this.root, 1), insert(this.root, 1, this.body));
  }

  /** The tree's visible rows and footer, when the pane shows the tree. */
  private showing(): { rows: TreeRow<RowValue>[]; footer: string } | null {
    const facts = this.treeFacts();
    if (facts === null) return null;
    this.roots = facts.roots;
    this.tree.invalidate();
    return { rows: [...this.tree.rows()], footer: facts.footer };
  }

  private draw(): ElementNode[] {
    const facts = this.showing();
    if (facts === null) return this.instead();
    this.rows = facts.rows;
    const footer = text(facts.footer);
    const tree = this.drawTree();
    this.treeUi = { ...tree, footer };
    return [tree.list, el("ui-text", { emphasis: "low", size: "small" }, [footer])];
  }

  /**
   * A virtual `ui-tree`: a click opens an item, All, or opens and closes a folder. A right-click,
   * the Menu key or Shift+F10 on a row opens the menu the tab gives it (the shell draws it and
   * selects the row first, which opens nothing: only a click does).
   */
  private drawTree(): { list: ElementNode<"ui-tree">; rows: VirtualRows } {
    const selected = this.selectedKey();
    const rows = virtualRows({ insert, remove }, () => this.rows.length, (i) => this.rowNode(i), { margin: 20 });
    const list = el(
      "ui-tree",
      // `keep`: the shell brings its scroll back.
      { count: this.rows.length, label: this.treeLabel(), density: "compact", typeahead: true, menu: this.links.menu, keep: "pane.tree", ...(selected !== null ? { selected: [selected] } : {}) },
      [],
      {
        range: ({ from, to }) => send(...rows.range(from, to)),
        toggle: ({ key, expanded }) => this.setOpen(key, expanded),
        // A click acts at once, as the links did; the arrows only move, Enter acts.
        select: ({ key, via }) => {
          if (via === "click") this.go(key);
        },
        activate: ({ key }) => this.go(key),
      },
    );
    rows.attach(list);
    return { list, rows };
  }

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    const r = this.rows[index];
    if (!r) return null;
    return el(
      "ui-list-item",
      { index, key: r.key, depth: r.depth, label: r.value.label, icon: r.value.icon, ...(r.expandable ? { expandable: true, expanded: r.expanded } : {}), ...(r.value.menuContext ? { menuContext: r.value.menuContext } : {}) },
      r.value.count !== undefined ? [el("ui-text", { emphasis: "low", size: "small" }, [new Intl.NumberFormat(this.w.locale).format(r.value.count)])] : [],
    );
  }

  /** A row pressed: All and an item open in the work area; a folder opens or closes. */
  private go(key: string): void {
    const { allHref, itemKey, itemHref } = this.links;
    if (key === ALL_KEY) navigate(allHref);
    else if (key.startsWith(itemKey)) navigate(itemHref(key.slice(itemKey.length)));
    else if (key.startsWith(FOLDER_KEY)) this.setOpen(key, !this.tree.isOpen(key));
  }

  private setOpen(key: string, open: boolean): void {
    if (!key.startsWith(FOLDER_KEY)) return;
    this.markOpen(key.slice(FOLDER_KEY.length), open);
    this.folders.set([...this.opened].slice(-KEPT_FOLDERS));
    this.render();
  }
}
