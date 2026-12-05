// The Mockups pane, lent to the Mockups tab's rail (`bar: tab:mockups`), as the Wiki's Pages pane
// is to its tab: the folder tree (folders open and close, the open mockup marked), a filter on the
// mockups' names, and New mockup. A pane does not know its workspace's address, so every way into
// the tab is a `papote:mockups/…` link, which the shell opens in the pane's own workspace.

import { ROOT_ID, el, insert, onContext, onEnvironmentChange, onInit, onViewEvent, remove, send, workspaceLink, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Listing } from "../shared/types.ts";
import { Backend } from "./data.ts";
import { KIND_ICONS, TAB, countMockups, folderHref, folderTree, matches, mockupHref, routeOf, type Folder } from "./model.ts";
import { words, type Words } from "./strings.ts";

const MAX_INDENT = 6;
const MAX_RESULTS = 50;

class MockupsPane {
  private w: Words;
  private backend: Backend;
  private listing: Listing | null = null;
  private error: string | null = null;
  private query = "";
  private readonly open = new Set<string>();
  private current: { id: string | null; folder: string } = { id: null, folder: "" };
  private root: ElementNode<"ui-stack"> | null = null;
  private body: ElementNode<"ui-stack"> | null = null;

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
    names.forEach((_, i) => this.open.add(names.slice(0, i + 1).join("/")));
  }

  async load(): Promise<void> {
    const listed = await this.backend.list();
    this.listing = listed.ok ? listed.value : this.listing;
    this.error = listed.ok ? null : listed.reason;
    this.render();
  }

  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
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
    this.body = el("ui-stack", { gap: 1 }, this.draw());
    send(remove(this.root, 1), insert(this.root, 1, this.body));
  }

  private draw(): ElementNode[] {
    const w = this.w;
    if (this.listing === null) return this.error === null ? [el("ui-spinner", { label: w.t("loading") })] : [el("ui-text", { tone: "danger" }, [w.t("loadFailed", { reason: this.error })])];
    if (this.listing.state === "no-folder") return [el("ui-text", { emphasis: "low" }, [w.t("noFolderTitle")])];
    const mockups = this.listing.mockups;
    if (this.query.trim() !== "") {
      const found = mockups.filter((m) => matches(m, this.query)).slice(0, MAX_RESULTS);
      if (found.length === 0) return [el("ui-text", { emphasis: "low" }, [w.t("noMatch", { query: this.query.trim() })])];
      return found.map((m) =>
        el("ui-stack", { gap: 0 }, [el("ui-link", { href: mockupHref(m.id) }, [m.name]), ...(m.dir === "" ? [] : [el("ui-text", { emphasis: "low", size: "small" }, [m.dir])])]),
      );
    }
    const tree = folderTree(mockups, w.locale);
    const atTop = this.current.id === null && this.current.folder === "";
    return [
      el("ui-row", { gap: 2, align: "center", justify: "between" }, [
        atTop ? el("ui-text", { emphasis: "high" }, [w.t("allMockups")]) : el("ui-link", { href: folderHref("") }, [w.t("allMockups")]),
        el("ui-badge", {}, [String(mockups.length)]),
      ]),
      el("ui-stack", { gap: 0 }, this.drawFolder(tree, 0)),
      el("ui-text", { emphasis: "low", size: "small" }, [w.t("paneFooter", { count: w.count(mockups.length), folder: this.listing.folder })]),
    ];
  }

  private drawFolder(folder: Folder, depth: number): ElementNode[] {
    const pad = Math.min(depth, MAX_INDENT) as 0 | 1 | 2 | 3 | 4 | 5 | 6;
    const rows: ElementNode[] = [];
    for (const sub of folder.folders) {
      const isOpen = this.open.has(sub.path);
      rows.push(
        el("ui-row", { gap: 1, align: "center", padInline: pad }, [
          el("ui-button", { emphasis: "low", size: "small", label: this.w.t("folderToggle", { name: sub.name }) }, [`${isOpen ? "▾" : "▸"} ${sub.name}`], { press: () => this.toggle(sub.path) }),
          el("ui-text", { emphasis: "low", size: "small" }, [String(countMockups(sub))]),
        ]),
      );
      if (isOpen) rows.push(...this.drawFolder(sub, depth + 1));
    }
    for (const m of folder.mockups) {
      const shown = m.id === this.current.id ? el("ui-text", { emphasis: "high" }, [m.name]) : el("ui-link", { href: mockupHref(m.id) }, [m.name]);
      rows.push(el("ui-row", { gap: 1, align: "center", padInline: pad }, [el("ui-badge", { icon: KIND_ICONS[m.kind] }, []), shown]));
    }
    return rows;
  }

  private toggle(path: string): void {
    if (this.open.has(path)) this.open.delete(path);
    else this.open.add(path);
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
