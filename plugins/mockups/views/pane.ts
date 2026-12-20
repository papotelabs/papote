// The Mockups pane, lent to the Mockups tab's rail (`bar: tab:mockups`), as the Wiki's Pages pane
// is to its tab: the folder tree (folders open and close, the open mockup marked), a filter on the
// mockups' names, and New mockup. A pane does not know its workspace's address, so every way into
// the tab is a `papote:mockups/…` link, which the shell opens in the pane's own workspace. A read
// that fails is told in a toast with Retry (views/failures.ts); its place says what is not loaded.

import {
  ROOT_ID,
  ReadTeller,
  TreeRows,
  countFolderItems,
  el,
  folderItems,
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
  virtualRows,
  workspaceLink,
  type ElementNode,
  type MutationRecord,
  type TreeItem,
  type TreeRow,
  type VirtualRows,
  type WireText,
} from "@papote/plugin/view";
import type { Listing, MockupSummary } from "../shared/types.ts";
import { Backend } from "./data.ts";
import { TOAST, again, notLoaded } from "./failures.ts";
import { KIND_ICONS, MOCKUP_MENU, TAB, folderHref, matches, menuContextOf, mockupHref, mockupTree, routeOf } from "./model.ts";
import { words, type Words } from "./strings.ts";

const MAX_RESULTS = 50;

/** The tree's row keys: All mockups, a folder by path, a mockup by id. */
const ALL_KEY = "all";
const FOLDER_KEY = "folder:";
const MOCKUP_KEY = "mockup:";

/** What a row of the tree draws, besides its key, depth and state. */
interface RowValue {
  label: string;
  icon: string;
  /** Mockups under it: All mockups and the folders. */
  count?: number;
  /** A mockup's facts for its right-click menu, as the tab gives them; a folder has none. */
  menuContext?: Record<string, string>;
}

class MockupsPane {
  private w: Words;
  private backend: Backend;
  private listing: Listing | null = null;
  /** Whether the last read of the listing failed: with no listing, its place says so. */
  private unread = false;
  private readonly listRead = new ReadTeller(TOAST.paneList);
  private query = "";
  /** Which folders are open (by row key), and the nodes it flattens: set by `rowsOf`. */
  private readonly tree = new TreeRows<RowValue>(() => this.roots);
  private roots: TreeItem<RowValue>[] = [];
  private current: { id: string | null; folder: string } = { id: null, folder: "" };
  private root: ElementNode<"ui-stack"> | null = null;
  private body: ElementNode<"ui-stack"> | null = null;
  /** The tree's visible rows, and its nodes while the body shows it. */
  private rows: TreeRow<RowValue>[] = [];
  private treeUi: { list: ElementNode<"ui-tree">; rows: VirtualRows; footer: WireText } | null = null;

  constructor(locale: string) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.mount();
  }

  /** The work area's address, when it shows the Mockups tab: the mockup or folder to mark. */
  setRoute(context: Record<string, unknown>): void {
    const route = typeof context.route === "object" && context.route !== null ? (context.route as Record<string, unknown>) : {};
    const path = route.tab === TAB && Array.isArray(route.path) ? route.path.filter((s): s is string => typeof s === "string") : [];
    const place = routeOf(path);
    const id = place.kind === "mockup" ? place.id : null;
    const folder = place.kind === "listing" ? place.folder : (id?.split("/").slice(0, -1).join("/") ?? "");
    this.current = { id, folder };
    const names = folder === "" ? [] : folder.split("/");
    names.forEach((_, i) => this.tree.setOpen(FOLDER_KEY + names.slice(0, i + 1).join("/"), true));
  }

  /** Reads the listing, keeping the one read before when it fails. `asked`: by the person (Retry), so a failure is told even when it is the same as the last. */
  async load(asked = false): Promise<void> {
    const listed = await this.backend.list();
    if (listed.ok) this.listing = listed.value;
    this.unread = !listed.ok;
    this.listRead.end(listed.ok ? null : this.w.t("loadFailed", { reason: listed.reason }), asked, again(this.w, () => void this.load(true)));
    this.render();
  }

  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.treeUi = null;
    const w = this.w;
    const field = el("ui-text-field", { label: w.t("filter"), placeholder: w.t("filterPlaceholder"), value: this.query, search: true, labelHidden: true }, [], {
      input: ({ value }) => {
        this.query = value;
        this.render();
      },
    });
    const head = el("ui-stack", { gap: 1 }, [field, el("ui-row", { justify: "end" }, [el("ui-link", { href: workspaceLink([TAB], { new: "1" }) }, [w.t("newMockup")])])]);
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

  /** The tree's rows and footer, when the pane shows the tree (a listing read, no filter). */
  private treeFacts(): { rows: TreeRow<RowValue>[]; footer: string } | null {
    const w = this.w;
    if (this.listing?.state !== "ok" || this.query.trim() !== "") return null;
    const mockups = this.listing.mockups;
    const root = mockupTree(mockups, w.locale);
    this.roots = [
      { key: ALL_KEY, value: { label: w.t("allMockups"), icon: "library", count: mockups.length } },
      ...folderItems<MockupSummary, RowValue>(
        root,
        (sub) => {
          const key = FOLDER_KEY + sub.path;
          return { key, value: { label: sub.name, icon: this.tree.isOpen(key) ? "folder-open" : "folder", count: countFolderItems(sub) } };
        },
        (m) => ({ key: MOCKUP_KEY + m.id, value: { label: m.name, icon: KIND_ICONS[m.kind], menuContext: menuContextOf(m) } }),
      ),
    ];
    this.tree.invalidate();
    return { rows: [...this.tree.rows()], footer: w.t("paneFooter", { count: w.count(mockups.length), folder: this.listing.folder }) };
  }

  private draw(): ElementNode[] {
    const w = this.w;
    if (this.listing === null) return [this.unread ? notLoaded(w, "mockupsNotLoaded", () => void this.load(true)) : el("ui-spinner", { label: w.t("loading") })];
    if (this.listing.state === "no-folder") return [el("ui-text", { emphasis: "low" }, [w.t("noFolderTitle")])];
    if (this.query.trim() !== "") {
      const found = this.listing.mockups.filter((m) => matches(m, this.query)).slice(0, MAX_RESULTS);
      if (found.length === 0) return [el("ui-text", { emphasis: "low" }, [w.t("noMatch", { query: this.query.trim() })])];
      return [el("ui-item-list", { label: w.t("filter") }, found.map((m) =>
        el("ui-list-item", { key: m.id, label: m.name, icon: KIND_ICONS[m.kind], ...(m.dir === "" ? {} : { detail: m.dir }) }, [el("ui-link", { href: mockupHref(m.id) }, [w.t("openMockup")])]),
      ))];
    }
    const facts = this.treeFacts();
    if (facts === null) return [];
    this.rows = facts.rows;
    const footer = text(facts.footer);
    const tree = this.drawTree();
    this.treeUi = { ...tree, footer };
    return [tree.list, el("ui-text", { emphasis: "low", size: "small" }, [footer])];
  }

  /** The row to mark: the mockup the work area shows, or the folder listed there. */
  private selectedKey(): string | null {
    if (this.current.id !== null) return MOCKUP_KEY + this.current.id;
    return this.current.folder === "" ? ALL_KEY : FOLDER_KEY + this.current.folder;
  }

  /**
   * A virtual `ui-tree`: a click opens a mockup, All mockups, or opens and closes a folder. A
   * right-click, the Menu key or Shift+F10 on a mockup opens the menu the tab gives it (the shell
   * draws it and selects the row first, which opens nothing: only a click does).
   */
  private drawTree(): { list: ElementNode<"ui-tree">; rows: VirtualRows } {
    const selected = this.selectedKey();
    const rows = virtualRows({ insert, remove }, () => this.rows.length, (i) => this.rowNode(i), { margin: 20 });
    const list = el(
      "ui-tree",
      { count: this.rows.length, label: this.w.t("mockupsTree"), density: "compact", typeahead: true, menu: MOCKUP_MENU, ...(selected !== null ? { selected: [selected] } : {}) },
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

  /** A row pressed: All mockups and a mockup open in the work area; a folder opens or closes. */
  private go(key: string): void {
    if (key === ALL_KEY) navigate(folderHref(""));
    else if (key.startsWith(MOCKUP_KEY)) navigate(mockupHref(key.slice(MOCKUP_KEY.length)));
    else if (key.startsWith(FOLDER_KEY)) this.setOpen(key, !this.tree.isOpen(key));
  }

  private setOpen(key: string, open: boolean): void {
    if (!key.startsWith(FOLDER_KEY)) return;
    this.tree.setOpen(key, open);
    this.render();
  }
}

let pane: MockupsPane | null = null;

onInit(async (context, init) => {
  pane = new MockupsPane(init.locale);
  pane.setRoute(context);
  pane.mount();
  await pane.load();
});

onContext((context) => {
  if (!pane) return;
  pane.setRoute(context);
  pane.render();
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
});

onViewEvent("changed", () => void pane?.load());
