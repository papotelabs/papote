// The Pages pane (wiki: Wiki plugin › The panes), lent to the Wiki tab's rail (`bar: tab:wiki`):
// the folder tree (folders open and close, the open page marked, a right-click on a page or a folder opens the
// place `wiki.page` with its facts), a search field that lists the
// matching pages, and New page. A pane does not know its workspace's address, so every way into the
// tab is a `papote:wiki/…` link, which the shell opens in the pane's own workspace. A read or a
// search that fails is told in a toast with Retry (views/failures.ts); its place says what is not loaded.

import {
  ROOT_ID,
  ReadTeller,
  el,
  insert,
  navigate,
  onContext,
  onEnvironmentChange,
  onInit,
  onViewEvent,
  remove,
  send,
  setProp,
  setText,
  text,
  TreeRows,
  countFolderItems,
  folderItems,
  virtualRows,
  workspaceLink,
  type ElementNode,
  type MutationRecord,
  type TreeItem,
  type VirtualRows,
  type WireText,
} from "@papote/plugin/view";
import type { Listing, SearchResults } from "../shared/types.ts";
import { Backend } from "./data.ts";
import { TOAST, again, notLoaded } from "./failures.ts";
import { FOLDER_SETTING, PAGE_MENU, folderHref, pageHref, pageMenu } from "./listing.ts";
import { docTree, findDoc, routeOf, type Folder } from "./model.ts";
import { words, type Words } from "./strings.ts";

/** The tree's row keys: All pages, a folder by path, a page by id. */
const ALL_KEY = "all";
const FOLDER_KEY = "folder:";
const PAGE_KEY = "page:";

/** One visible row of the tree. */
interface TreeRow {
  key: string;
  depth: number;
  label: string;
  icon: string;
  /** Pages under it: All pages and the folders. */
  count?: number;
  /** A folder: whether it is open. */
  expanded?: boolean;
  /** The facts of the place `wiki.page` a right-click opens: a page's, or a folder's `{ folder }` (All pages has none). */
  menuContext?: Record<string, unknown>;
}

class PagesPane {
  private w: Words;
  private backend: Backend;
  private listing: Listing | null = null;
  /** Whether the last read of the listing failed: with no listing, its place says so. */
  private unread = false;
  private readonly listRead = new ReadTeller(TOAST.paneList);
  private query = "";
  private results: SearchResults | null = null;
  /** Whether the search shown failed: its place says so. */
  private unsearched = false;
  private readonly searchRead = new ReadTeller(TOAST.search);
  /** Which folders are open (by row key), and the nodes it flattens: set by `flatten`. */
  private readonly tree = new TreeRows<Omit<TreeRow, "key" | "depth" | "expanded">>(() => this.roots);
  private roots: TreeItem<Omit<TreeRow, "key" | "depth" | "expanded">>[] = [];
  /** The page the work area shows, by id, and the folder it is in. */
  private current: { id: string | null; folder: string } = { id: null, folder: "" };
  private route: string[] = [];
  private root: ElementNode<"ui-stack"> | null = null;
  private body: ElementNode<"ui-stack"> | null = null;
  /** The tree's visible rows, and its nodes while the body shows it. */
  private rows: TreeRow[] = [];
  private treeUi: { list: ElementNode<"ui-tree">; rows: VirtualRows; footer: WireText } | null = null;
  /** Whether a search is waiting for the backend's answer, and whether it is to be asked again once it has it. */
  private searching = false;
  private searchAgain = false;
  private drawAfterSearch = false;

  constructor(locale: string) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.mount();
  }

  /** The work area's address, when it shows the Wiki tab: the page or folder to mark. */
  setRoute(context: Record<string, unknown>): void {
    const route = typeof context.route === "object" && context.route !== null ? (context.route as Record<string, unknown>) : {};
    this.route = route.tab === "wiki" && Array.isArray(route.path) ? route.path.filter((s): s is string => typeof s === "string") : [];
    this.place();
  }

  private place(): void {
    const route = routeOf(this.route);
    const docs = this.listing?.state === "ok" ? this.listing.docs : [];
    const doc = route.kind === "page" ? findDoc(docs, route.ref) : undefined;
    let folder = "";
    if (doc) folder = doc.dir;
    else if (route.kind === "listing") folder = route.folder;
    this.current = { id: doc?.id ?? null, folder };
    // The folders down to the one shown open.
    const names = folder === "" ? [] : folder.split("/");
    names.forEach((_, i) => this.tree.setOpen(FOLDER_KEY + names.slice(0, i + 1).join("/"), true));
  }

  /** Reads the listing, keeping the one read before when it fails. `asked`: by the person (Retry), so a failure is told even when it is the same as the last. */
  async load(asked = false): Promise<void> {
    const listed = await this.backend.list();
    if (listed.ok) this.listing = listed.value;
    this.unread = !listed.ok;
    this.listRead.end(listed.ok ? null : this.w.t("loadFailed", { reason: listed.reason }), asked, again(this.w, () => void this.load(true)));
    this.place();
    if (this.query.trim() !== "") await this.search(this.query, false);
    this.render();
  }

  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.treeUi = null;
    const w = this.w;
    const field = el("ui-text-field", { label: w.t("searchLabel"), placeholder: w.t("searchPlaceholder"), value: this.query }, [], {
      input: ({ value }) => void this.search(value),
    });
    const head = el("ui-stack", { gap: 1 }, [field, el("ui-row", { justify: "end" }, [el("ui-link", { href: workspaceLink(["wiki"], { new: "1" }) }, [w.t("newPage")])])]);
    this.body = el("ui-stack", { gap: 1 }, this.draw());
    this.root = el("ui-stack", { gap: 2, pad: 2 }, [head, this.body]);
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
  }

  render(): void {
    if (!this.root || !this.body) return;
    // The tree shown already is updated where it stands, so it keeps its focus and scroll.
    const ui = this.treeUi;
    const facts = this.treeFacts();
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

  /**
   * Searches for `query` and draws, unless `draw` is false: the caller draws once it has more to show.
   * One search at a time: each reads every page, and the plugin answers its calls one by one, so
   * keys typed while one is asked only change the query, which is asked once that one answers.
   * A search the person asked for (typed, Retry) tells its failure each time; one asked again with
   * the listing (`draw` false) only a new one.
   */
  private async search(query: string, draw = true): Promise<void> {
    this.query = query;
    if (query.trim() === "") {
      this.results = null;
      this.unsearched = false;
      if (draw) this.render();
      return;
    }
    this.drawAfterSearch ||= draw;
    if (this.searching) {
      this.searchAgain = true;
      return;
    }
    this.searching = true;
    do {
      this.searchAgain = false;
      const asked = this.query;
      const found = await this.backend.search(asked);
      // An answer to a query since changed is dropped: the loop asks the new one, or it was cleared.
      if (this.query !== asked) continue;
      this.results = found.ok ? found.value : null;
      this.unsearched = !found.ok;
      this.searchRead.end(found.ok ? null : this.w.t("searchFailed", { reason: found.reason }), this.drawAfterSearch, again(this.w, () => void this.search(this.query)));
    } while (this.searchAgain && this.query.trim() !== "");
    this.searching = false;
    if (this.drawAfterSearch) this.render();
    this.drawAfterSearch = false;
  }

  /** The tree's rows and footer, when the pane shows the tree (no search, a wiki read). */
  private treeFacts(): { rows: TreeRow[]; footer: string } | null {
    const w = this.w;
    if (this.listing?.state !== "ok" || this.query.trim() !== "") return null;
    const tree = docTree(this.listing.docs, w.locale);
    const total = countFolderItems(tree);
    const counts = this.listing.orphans.length === 0 ? w.plural("pages", total) : w.t("both", { first: w.plural("pages", total), second: w.plural("unlisted", this.listing.orphans.length) });
    return { rows: this.flatten(tree, total), footer: w.t("paneFooter", { counts, folder: this.listing.folder }) };
  }

  private draw(): ElementNode[] {
    const w = this.w;
    if (this.listing === null) return [this.unread ? notLoaded(w, "wikiNotLoaded", () => void this.load(true)) : el("ui-spinner", { label: w.t("loading") })];
    if (this.listing.state === "no-folder") {
      return [el("ui-text", { emphasis: "low" }, [w.t("noFolderTitle")]), el("ui-text", { size: "small" }, [el("ui-link", { href: FOLDER_SETTING }, [w.t("noFolderChoose")])])];
    }
    if (this.query.trim() !== "") return this.drawResults();
    const facts = this.treeFacts();
    if (facts === null) return [];
    this.rows = facts.rows;
    const footer = text(facts.footer);
    const list = this.drawTree();
    this.treeUi = { ...list, footer };
    return [list.list, el("ui-text", { emphasis: "low", size: "small" }, [footer])];
  }

  /** The tree's rows: All pages, then the folders (open ones with their content) and the pages. */
  private flatten(root: Folder, total: number): TreeRow[] {
    this.roots = [
      { key: ALL_KEY, value: { label: this.w.t("allPages"), icon: "library", count: total } },
      ...folderItems(
        root,
        (sub) => {
          const key = FOLDER_KEY + sub.path;
          return { key, value: { label: sub.name, icon: this.tree.isOpen(key) ? "folder-open" : "folder", count: countFolderItems(sub), menuContext: { folder: sub.path } } };
        },
        (doc) => ({ key: PAGE_KEY + doc.id, value: { label: doc.name, icon: "file-text", menuContext: pageMenu(doc).menuContext } }),
      ),
    ];
    this.tree.invalidate();
    return this.tree.rows().map((r) => ({ key: r.key, depth: r.depth, ...(r.expandable ? { expanded: r.expanded } : {}), ...r.value }));
  }

  /** The row to mark: the page the work area shows, or the folder listed there. */
  private selectedKey(): string | null {
    if (this.current.id !== null) return PAGE_KEY + this.current.id;
    if (routeOf(this.route).kind !== "listing") return null;
    return this.current.folder === "" ? ALL_KEY : FOLDER_KEY + this.current.folder;
  }

  /** A virtual `ui-tree`, as the Files Explorer's: a click opens a page or opens and closes a folder. */
  private drawTree(): { list: ElementNode<"ui-tree">; rows: VirtualRows } {
    const selected = this.selectedKey();
    const rows = virtualRows({ insert, remove }, () => this.rows.length, (i) => this.rowNode(i), { margin: 20 });
    const list = el(
      "ui-tree",
      { count: this.rows.length, label: this.w.t("pagesTree"), density: "compact", typeahead: true, menu: PAGE_MENU, ...(selected !== null ? { selected: [selected] } : {}) },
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
      { index, key: r.key, depth: r.depth, label: r.label, icon: r.icon, ...(r.expanded !== undefined ? { expandable: true, expanded: r.expanded } : {}), ...(r.menuContext ? { menuContext: r.menuContext } : {}) },
      r.count !== undefined ? [el("ui-text", { emphasis: "low", size: "small" }, [new Intl.NumberFormat(this.w.locale).format(r.count)])] : [],
    );
  }

  /** A row pressed: All pages and a page open in the work area; a folder opens or closes. */
  private go(key: string): void {
    if (key === ALL_KEY) navigate(folderHref(""));
    else if (key.startsWith(PAGE_KEY)) navigate(pageHref(key.slice(PAGE_KEY.length)));
    else if (key.startsWith(FOLDER_KEY)) this.setOpen(key, !this.tree.isOpen(key));
  }

  private setOpen(key: string, open: boolean): void {
    if (!key.startsWith(FOLDER_KEY)) return;
    this.tree.setOpen(key, open);
    this.render();
  }

  private drawResults(): ElementNode[] {
    const w = this.w;
    if (this.unsearched) return [notLoaded(w, "resultsNotLoaded", () => void this.search(this.query))];
    const results = this.results;
    if (results === null) return [el("ui-spinner", { label: w.t("loading") })];
    if (results.total === 0) return [el("ui-text", { emphasis: "low" }, [w.t("noMatch", { query: this.query.trim() })])];
    const hits = results.hits.map((hit) => {
      const detail = [hit.dir, hit.excerpt].filter((part) => part !== "").join(" · ");
      return el("ui-list-item", { key: hit.id, label: hit.name, ...(detail === "" ? {} : { detail }) }, [el("ui-link", { href: pageHref(hit.id) }, [w.t("menuOpen")])]);
    });
    const rows: ElementNode[] = [el("ui-item-list", { label: w.t("searchLabel") }, hits)];
    if (results.total > results.hits.length) rows.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("shownOf", { shown: results.hits.length, total: results.total })]));
    return rows;
  }
}

let pane: PagesPane | null = null;

onInit(async (context, init) => {
  pane = new PagesPane(init.locale);
  pane.setRoute(context);
  pane.mount();
  await pane.load();
});

onContext((context) => {
  if (!pane) return;
  // The listing is read again on `changed`; a move of the work area only marks another page.
  pane.setRoute(context);
  pane.render();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
});

onViewEvent("changed", () => void pane?.load());
