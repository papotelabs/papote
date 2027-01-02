// The Pages pane (wiki: Wiki plugin › The panes), lent to the Wiki tab's rail (`bar: tab:wiki`):
// the folder tree (folders open and close, the open page marked, a right-click on a page or a folder opens the
// place `wiki.page` with its facts), a search field that lists the
// matching pages, and New page. A pane does not know its workspace's address, so every way into the
// tab is a `papote:wiki/…` link, which the shell opens in the pane's own workspace. A read or a
// search that fails is told in a toast with Retry (views/failures.ts); its place says what is not loaded.

import { FolderTreePane, folderKeyOf, type TreeFacts } from "@papote/plugin-common/foldertree";
import { runPane, tabRoutePath } from "@papote/plugin-common/hosting";
import { ReadTeller, countFolderItems, el, keptState, workspaceLink, type ElementNode } from "@papote/plugin/view";
import type { Listing, SearchResults } from "../shared/types.ts";
import { bindLocale } from "./bind.ts";
import type { Backend } from "./data.ts";
import { TOAST, again, notLoaded } from "./failures.ts";
import { FOLDER_SETTING, PAGE_MENU, folderHref, pageHref, pageMenu } from "./listing.ts";
import { docTree, findDoc, routeOf } from "./model.ts";
import type { Words } from "./strings.ts";

/** The key of a page's row in the tree: this and its id. */
const PAGE_KEY = "page:";

/** The search typed in the pane, kept across the end of its worker (typed text: written after a pause); the results are asked again. */
const keptQuery = keptState().field("pages.query", "", (v) => (typeof v === "string" && v.length <= 500 ? v : undefined), { typed: true });

class PagesPane extends FolderTreePane<Words, Backend, Listing> {
  private query = "";
  private results: SearchResults | null = null;
  /** Whether the search shown failed: its place says so. */
  private unsearched = false;
  private readonly searchRead = new ReadTeller(TOAST.search);
  /** The page the work area shows, by id, and the folder it is in. */
  private current: { id: string | null; folder: string } = { id: null, folder: "" };
  private route: string[] = [];
  /** Whether a search is waiting for the backend's answer, and whether it is to be asked again once it has it. */
  private searching = false;
  private searchAgain = false;
  private drawAfterSearch = false;

  constructor(locale: string) {
    super(locale, bindLocale, { itemKey: PAGE_KEY, menu: PAGE_MENU, listRead: new ReadTeller(TOAST.paneList), allHref: folderHref(""), itemHref: pageHref });
  }

  /** The work area's address, when it shows the Wiki tab: the page or folder to mark. */
  setRoute(context: Record<string, unknown>): void {
    this.route = tabRoutePath(context, "wiki");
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
    this.openDownTo(folder);
  }

  protected override restore(): void {
    this.query = keptQuery.get();
  }

  async load(asked = false): Promise<void> {
    await this.kept();
    await this.readListing(asked, again(this.w, () => void this.load(true)));
    this.place();
    if (this.query.trim() !== "") await this.search(this.query, false);
    this.render();
  }

  protected head(): ElementNode {
    const w = this.w;
    const field = el("ui-text-field", { label: w.t("searchLabel"), labelHidden: true, search: true, placeholder: w.t("searchPlaceholder"), value: this.query }, [], {
      input: ({ value }) => {
        keptQuery.set(value);
        void this.search(value);
      },
    });
    return el("ui-stack", { gap: 1 }, [field, el("ui-row", { justify: "end" }, [el("ui-link", { href: workspaceLink(["wiki"], { new: "1" }) }, [w.t("newPage")])])]);
  }

  protected treeLabel(): string {
    return this.w.t("pagesTree");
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

  /** The tree's roots and footer, when the pane shows the tree (no search, a wiki read). */
  protected treeFacts(): TreeFacts | null {
    const w = this.w;
    if (this.listing?.state !== "ok" || this.query.trim() !== "") return null;
    const tree = docTree(this.listing.docs, w.locale);
    const total = countFolderItems(tree);
    const counts = this.listing.orphans.length === 0 ? w.plural("pages", total) : w.t("both", { first: w.plural("pages", total), second: w.plural("unlisted", this.listing.orphans.length) });
    const roots = this.rootsOf(
      tree,
      { label: w.t("allPages"), count: total },
      (doc) => ({ key: PAGE_KEY + doc.id, value: { label: doc.name, icon: "file-text", menuContext: pageMenu(doc).menuContext } }),
      (path) => ({ folder: path }),
    );
    return { roots, footer: w.t("paneFooter", { counts, folder: this.listing.folder }) };
  }

  /** What the body shows without the tree: loading, not loaded, no folder, or the search's results. */
  protected instead(): ElementNode[] {
    const w = this.w;
    if (this.listing === null) return [this.unread ? notLoaded(w, "wikiNotLoaded", () => void this.load(true)) : el("ui-spinner", { label: w.t("loading") })];
    if (this.listing.state === "no-folder") {
      return [el("ui-text", { emphasis: "low" }, [w.t("noFolderTitle")]), el("ui-text", { size: "small" }, [el("ui-link", { href: FOLDER_SETTING }, [w.t("noFolderChoose")])])];
    }
    return this.drawResults();
  }

  /** The row to mark: the page the work area shows, or the folder listed there. */
  protected selectedKey(): string | null {
    if (this.current.id !== null) return PAGE_KEY + this.current.id;
    if (routeOf(this.route).kind !== "listing") return null;
    return folderKeyOf(this.current.folder);
  }

  private drawResults(): ElementNode[] {
    const w = this.w;
    if (this.unsearched) return [notLoaded(w, "resultsNotLoaded", () => void this.search(this.query))];
    const results = this.results;
    if (results === null) return [el("ui-spinner", { label: w.t("loading") })];
    if (results.total === 0) return [el("ui-text", { emphasis: "low" }, [w.t("noMatch", { query: this.query.trim() })])];
    // The title is the link (a row with no label draws its children as its first line), then the folder and the excerpt.
    const hits = results.hits.map((hit) => {
      const detail = [hit.dir, hit.excerpt].filter((part) => part !== "").join(" · ");
      return el("ui-list-item", { key: hit.id, ...(detail === "" ? {} : { detail }) }, [el("ui-link", { href: pageHref(hit.id) }, [hit.name])]);
    });
    const rows: ElementNode[] = [el("ui-item-list", { label: w.t("searchLabel") }, hits)];
    if (results.total > results.hits.length) rows.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("shownOf", { shown: results.hits.length, total: results.total })]));
    return rows;
  }
}

runPane((locale) => new PagesPane(locale));
