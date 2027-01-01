// The Mockups pane, lent to the Mockups tab's rail (`bar: tab:mockups`), as the Wiki's Pages pane
// is to its tab, drawn alike: a search on the mockups' names, New mockup, then the folder tree
// (folders open and close, the open mockup marked) or the mockups found, each name a link. A pane does not know its workspace's address, so every way into
// the tab is a `papote:mockups/…` link, which the shell opens in the pane's own workspace. A read
// that fails is told in a toast with Retry (views/failures.ts); its place says what is not loaded.

import { FolderTreePane, folderKeyOf, type TreeFacts } from "@papote/plugin-common/foldertree";
import { runPane, tabRoutePath } from "@papote/plugin-common/hosting";
import { ReadTeller, el, keptState, workspaceLink, type ElementNode } from "@papote/plugin/view";
import type { Listing } from "../shared/types.ts";
import { bindLocale } from "./bind.ts";
import type { Backend } from "./data.ts";
import { TOAST, again, notLoaded } from "./failures.ts";
import { KIND_ICONS, MOCKUP_MENU, TAB, folderHref, matches, menuContextOf, mockupHref, mockupTree, routeOf } from "./model.ts";
import type { Words } from "./strings.ts";

const MAX_RESULTS = 50;

/** The key of a mockup's row in the tree: this and its id. */
const MOCKUP_KEY = "mockup:";

/** The filter typed in the pane, kept across the end of its worker (typed text: written after a pause). */
const keptFilter = keptState().field("pane.filter", "", (v) => (typeof v === "string" && v.length <= 500 ? v : undefined), { typed: true });

class MockupsPane extends FolderTreePane<Words, Backend, Listing> {
  private query = "";
  private current: { id: string | null; folder: string } = { id: null, folder: "" };

  constructor(locale: string) {
    super(locale, bindLocale, { itemKey: MOCKUP_KEY, menu: MOCKUP_MENU, listRead: new ReadTeller(TOAST.paneList), allHref: folderHref(""), itemHref: mockupHref });
  }

  /** The work area's address, when it shows the Mockups tab: the mockup or folder to mark. */
  setRoute(context: Record<string, unknown>): void {
    const place = routeOf(tabRoutePath(context, TAB));
    const id = place.kind === "mockup" ? place.id : null;
    const folder = place.kind === "listing" ? place.folder : (id?.split("/").slice(0, -1).join("/") ?? "");
    this.current = { id, folder };
    this.openDownTo(folder);
  }

  protected override restore(): void {
    this.query = keptFilter.get();
  }

  async load(asked = false): Promise<void> {
    await this.kept();
    await this.readListing(asked, again(this.w, () => void this.load(true)));
    this.render();
  }

  protected head(): ElementNode {
    const w = this.w;
    const field = el("ui-text-field", { label: w.t("filter"), placeholder: w.t("filterPlaceholder"), value: this.query, search: true, labelHidden: true }, [], {
      input: ({ value }) => {
        this.query = value;
        keptFilter.set(value);
        this.render();
      },
    });
    return el("ui-stack", { gap: 1 }, [field, el("ui-row", { justify: "end" }, [el("ui-link", { href: workspaceLink([TAB], { new: "1" }) }, [w.t("newMockup")])])]);
  }

  protected treeLabel(): string {
    return this.w.t("mockupsTree");
  }

  /** The tree's roots and footer, when the pane shows the tree (a listing read, no filter). */
  protected treeFacts(): TreeFacts | null {
    const w = this.w;
    if (this.listing?.state !== "ok" || this.query.trim() !== "") return null;
    const mockups = this.listing.mockups;
    const roots = this.rootsOf(
      mockupTree(mockups, w.locale),
      { label: w.t("allMockups"), count: mockups.length },
      (m) => ({ key: MOCKUP_KEY + m.id, value: { label: m.name, icon: KIND_ICONS[m.kind], menuContext: menuContextOf(m) } }),
    );
    return { roots, footer: w.t("paneFooter", { count: w.count(mockups.length), folder: this.listing.folder }) };
  }

  /** What the body shows without the tree: loading, not loaded, no folder, or the mockups the filter finds. */
  protected instead(): ElementNode[] {
    const w = this.w;
    if (this.listing === null) return [this.unread ? notLoaded(w, "mockupsNotLoaded", () => void this.load(true)) : el("ui-spinner", { label: w.t("loading") })];
    if (this.listing.state === "no-folder") return [el("ui-text", { emphasis: "low" }, [w.t("noFolderTitle")])];
    const found = this.listing.mockups.filter((m) => matches(m, this.query)).slice(0, MAX_RESULTS);
    if (found.length === 0) return [el("ui-text", { emphasis: "low" }, [w.t("noMatch", { query: this.query.trim() })])];
    // The name is the link (a row with no label draws its children as its first line), then the folder.
    return [el("ui-item-list", { label: w.t("filter") }, found.map((m) =>
      el("ui-list-item", { key: m.id, icon: KIND_ICONS[m.kind], ...(m.dir === "" ? {} : { detail: m.dir }) }, [el("ui-link", { href: mockupHref(m.id) }, [m.name])]),
    ))];
  }

  /** The row to mark: the mockup the work area shows, or the folder listed there. */
  protected selectedKey(): string | null {
    return this.current.id !== null ? MOCKUP_KEY + this.current.id : folderKeyOf(this.current.folder);
  }
}

runPane((locale) => new MockupsPane(locale));
