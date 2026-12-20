// The Wiki tab (wiki: Wiki plugin › The tab): holds what is shown (the listing read from the
// backend, the page open, the forms) and draws it again after each change. Its address is the
// view's own part of `/w/<ws>/wiki/…`: nothing for the top listing, `~folder/<a>/<b>` for a folder,
// `<id or name>[/<heading>]` for a page; the hint `?new=1` opens the New page form. It also draws the
// menus a right-click opens on a folder's card or an unlisted page, and does the Settings and Delete
// the shell's menu on a page asks for (`menuAction`).

import { ROOT_ID, allFolders, announce, el, findFolder, folderPath, insert, navigate, remove, send, fileLink, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import type { DocRecord, Listing, Orphan, Source } from "../shared/types.ts";
import { Backend, type Outcome } from "./data.ts";
import { emptySource, newPageForm, settingsDialog, sourceDialog, sourceOf, type PageForm, type SettingsForm, type SourceForm } from "./forms.ts";
import { FOLDER_SETTING, breadcrumb, folderCounts, folderMenuNode, listingBody, orphanMenuNode, pageMenu, type MenuAt } from "./listing.ts";
import { docTree, findDoc, headings, nameTaken, pagePath, routeOf, sameSource, type Folder, type WikiRoute } from "./model.ts";
import { pageBody, pageHeader, type PageActions } from "./pageView.ts";
import { headingSlug } from "./slug.ts";
import { words, type Words } from "./strings.ts";

type Notice = { text: string; tone: "success" | "warning" | "danger" };
type Opened = { id: string; record: DocRecord | null; error: string | null };

export class WikiTab implements PageActions {
  private w: Words;
  private backend: Backend;
  private route: WikiRoute = { kind: "listing", folder: "" };
  private listing: Listing | null = null;
  private loadError: string | null = null;
  private opened: Opened | null = null;
  private newForm: PageForm | null = null;
  private settings: SettingsForm | null = null;
  private source: SourceForm | null = null;
  private confirming: string | null = null;
  private confirmingOrphan: string | null = null;
  /** The menu a right-click opened on a folder's card or an unlisted page's row, at the point. */
  private menu: { kind: "folder"; path: string; at: MenuAt } | { kind: "orphan"; orphan: Orphan; at: MenuAt } | null = null;
  /** A page's Settings or Delete asked from a menu while another place was shown: done once the page is. */
  private pending: { action: "settings" | "delete"; id: string } | null = null;
  private sourcesOpen = false;
  private scrollSeq = 0;
  private notice: Notice | null = null;
  private root: ElementNode<"ui-stack"> | null = null;
  private shown = false;
  /** The last load asked: an older one that answers late is dropped. */
  private asked = 0;

  constructor(locale: string) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.render();
  }

  /** Takes the address: where to go, and the `new` hint, which is dropped once followed. */
  setPlace(path: string[], query: Record<string, string>): void {
    const route = routeOf(path);
    const moved = JSON.stringify(route) !== JSON.stringify(this.route);
    if (moved) {
      this.confirming = null;
      this.confirmingOrphan = null;
      this.menu = null;
      this.notice = null;
      if (route.kind === "page" && route.heading !== null) this.scrollSeq += 1;
    }
    this.route = route;
    const pending = this.pending;
    if (pending && route.kind === "page" && (route.ref === pending.id || findDoc(this.docs(), route.ref)?.id === pending.id)) {
      this.pending = null;
      this.confirming = pending.id;
    } else if (pending && moved) {
      this.pending = null;
    }
    if (query.new === "1") {
      this.newForm = { name: "", dir: route.kind === "listing" ? route.folder : "", description: "", error: null };
      navigate({ query: {}, replace: true });
    }
  }

  /** Reads the listing, and the page the address names, then draws. */
  async load(): Promise<void> {
    const seq = ++this.asked;
    const listed = await this.backend.list();
    // A newer load was asked while this one waited: its answer is the one to show.
    if (seq !== this.asked) return;
    this.listing = listed.ok ? listed.value : this.listing;
    this.loadError = listed.ok ? null : listed.reason;
    await this.openPage(seq);
    if (seq !== this.asked) return;
    this.render();
  }

  private docs() {
    return this.listing?.state === "ok" ? this.listing.docs : [];
  }

  private async openPage(seq: number): Promise<void> {
    if (this.route.kind !== "page") {
      this.opened = null;
      return;
    }
    const doc = findDoc(this.docs(), this.route.ref);
    if (!doc) {
      this.opened = null;
      return;
    }
    const got = await this.backend.get(doc.id);
    if (seq !== this.asked) return;
    this.opened = { id: doc.id, record: got.ok ? got.value : null, error: got.ok ? null : got.reason };
  }

  mount(): void {
    this.root = el("ui-stack", { gap: 0 }, this.framed(this.plainHeader(), [el("ui-spinner", { label: this.w.t("loading") })]));
    send(insert(ROOT_ID, 0, this.root));
  }

  render(): void {
    if (!this.root) return;
    const out: MutationRecord[] = [remove(ROOT_ID, 0)];
    this.root = el("ui-stack", { gap: 0 }, this.draw());
    out.push(insert(ROOT_ID, 0, this.root));
    this.shown = true;
    send(...out);
  }

  /** A page of the tab: its header, then its body with the tab's padding. */
  private framed(header: ElementNode, body: ElementNode[]): ElementNode[] {
    return [header, el("ui-stack", { gap: 3, pad: 3 }, body)];
  }

  private draw(): ElementNode[] {
    const w = this.w;
    const listing = this.listing;
    if (listing === null) {
      if (this.loadError === null) return this.framed(this.plainHeader(), [el("ui-spinner", { label: w.t("loading") })]);
      return this.framed(this.plainHeader(), [this.failure(w.t("loadFailed", { reason: this.loadError }))]);
    }
    if (listing.state === "no-folder") {
      const choose = el("ui-link", { href: FOLDER_SETTING }, [w.t("noFolderChoose")]);
      return this.framed(this.plainHeader(), [el("ui-empty", { title: w.t("noFolderTitle"), text: w.t("noFolderText"), icon: "folder" }, [choose])]);
    }
    const out: ElementNode[] = [];
    if (this.loadError !== null) out.push(this.failure(w.t("loadFailed", { reason: this.loadError })));
    if (this.notice) out.push(el("ui-callout", { tone: this.notice.tone }, [this.notice.text]));
    const tree = docTree(listing.docs, w.locale);
    const folders = allFolders(tree);
    if (this.route.kind === "page") return this.drawPage(this.route, listing.file, folders, out);
    const folder = findFolder(tree, this.route.folder);
    const header = this.header(this.route.folder, folder ?? null);
    if (this.newForm) out.push(newPageForm(w, this.newForm, folders, { submit: () => void this.submitNew(), cancel: () => this.closeNew() }));
    if (!folder) {
      out.push(el("ui-empty", { title: w.t("noSuchFolder", { name: this.route.folder }), icon: "folder" }, [this.allPagesLink()]));
      return this.framed(header, out);
    }
    out.push(breadcrumb(w, this.route.folder, true));
    if (listing.docs.length === 0 && listing.orphans.length === 0) out.push(el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText"), icon: "file-text" }, [this.newPageButton()]));
    out.push(...listingBody(w, { folder, wikiFolder: listing.folder, file: listing.file, orphans: listing.orphans, confirming: this.confirming, confirmingOrphan: this.confirmingOrphan }, this), ...this.dialogs(folders));
    const menu = this.menuNode();
    if (menu) out.push(menu);
    return this.framed(header, out);
  }

  private menuNode(): ElementNode | null {
    const menu = this.menu;
    if (!menu) return null;
    const w = this.w;
    const close = () => this.closeMenu();
    // The shell closes a menu once an item is chosen; the tab forgets it then too.
    const then = (fn: () => void) => () => {
      this.menu = null;
      fn();
      this.render();
    };
    if (menu.kind === "folder") {
      const name = menu.path.split("/").pop() ?? menu.path;
      return folderMenuNode(w, name, menu.at, {
        open: then(() => navigate({ path: folderPath(menu.path) })),
        newPage: then(() => this.openNewIn(menu.path)),
        close,
      });
    }
    const orphan = menu.orphan;
    return orphanMenuNode(w, orphan, menu.at, {
      openFile: then(() => navigate(fileLink(orphan.page))),
      adopt: then(() => void this.adopt(orphan.path)),
      remove: then(() => this.askDeleteOrphan(orphan.path)),
      close,
    });
  }

  folderMenu(path: string, at: MenuAt): void {
    this.menu = { kind: "folder", path, at };
    this.render();
  }

  orphanMenu(orphan: Orphan, at: MenuAt): void {
    this.menu = { kind: "orphan", orphan, at };
    this.render();
  }

  private closeMenu(): void {
    if (!this.menu) return;
    this.menu = null;
    this.render();
  }

  /**
   * The Settings or Delete of a page chosen in the shell's menu on the place `wiki.page` (the backend
   * sends it as the view event `action`). Done in place when the page's card or the page is shown;
   * otherwise the tab goes to the page, and the delete is asked once it is there.
   */
  menuAction(action: string, id: string): void {
    if (action !== "settings" && action !== "delete") return;
    const doc = this.docs().find((d) => d.id === id);
    if (!doc) return;
    const shown = this.route.kind === "page" ? findDoc(this.docs(), this.route.ref)?.id === id : this.route.folder === doc.dir;
    if (shown) {
      if (action === "settings") this.openSettings(id);
      else this.askDelete(id);
      return;
    }
    if (action === "settings") this.openSettings(id);
    else this.pending = { action, id };
    navigate({ path: pagePath(id) });
  }

  /** The header while nothing is listed (loading, failed, no folder): Wiki, no actions. */
  private plainHeader(): ElementNode {
    return el("ui-page-header", { title: this.w.t("wiki"), icon: "book-open" });
  }

  /** A listing's header: the folder's name (Wiki at the top), its counts, Refresh and New page. */
  private header(path: string, folder: Folder | null): ElementNode {
    const w = this.w;
    const title = path === "" ? w.t("wiki") : (path.split("/").pop() ?? path);
    const items: ToolbarItem[] = [
      { key: "refresh", label: w.t("refreshLabel"), icon: "refresh-cw", iconOnly: true, show: "auto" },
      { key: "new", label: w.t("newPage"), icon: "plus", tone: "primary" },
    ];
    const toolbar = el("ui-page-toolbar", { label: w.t("wikiActions"), overflowLabel: w.t("moreActions"), items }, [], {
      press: ({ key }) => (key === "new" ? this.openNew() : void this.refresh()),
    });
    return el("ui-page-header", { title, icon: path === "" ? "book-open" : "folder", ...(folder ? { meta: folderCounts(w, folder) } : {}) }, [toolbar]);
  }

  private newPageButton(): ElementNode {
    return el("ui-button", { tone: "primary", icon: "plus" }, [this.w.t("newPage")], { press: () => this.openNew() });
  }

  private allPagesLink(): ElementNode {
    return el("ui-button", {}, [this.w.t("backToAll")], { press: () => navigate({ path: [] }) });
  }

  private failure(text: string): ElementNode {
    return el("ui-error-state", { title: text, retryLabel: this.w.t("tryAgain") }, [], { retry: () => void this.refresh() });
  }

  /** A page: `notes` (a failed read, the last action's outcome) above its body, under its header. */
  private drawPage(route: Extract<WikiRoute, { kind: "page" }>, file: string, folders: string[], notes: ElementNode[]): ElementNode[] {
    const w = this.w;
    const doc = findDoc(this.docs(), route.ref);
    if (!doc) return this.framed(this.plainHeader(), [...notes, el("ui-empty", { title: w.t("noSuchPage", { ref: route.ref }), icon: "file-text" }, [this.allPagesLink()])]);
    const opened = this.opened?.id === doc.id ? this.opened : null;
    if (!opened?.record) {
      const head = el("ui-page-header", { title: doc.name, icon: "file-text" });
      if (opened?.error) return this.framed(head, [...notes, this.failure(w.t("pageFailed", { reason: opened.error })), this.allPagesLink()]);
      return this.framed(head, [...notes, el("ui-spinner", { label: w.t("loading") })]);
    }
    const record = opened.record;
    // The address may hold the heading's text (`The restart button`) or its anchor: both give the anchor.
    const anchor = route.heading === null ? null : headingSlug(route.heading, new Map());
    const missing = anchor !== null && !headings(record.documentation).some((h) => h.anchor === anchor);
    const state = { doc: record, heading: route.heading, anchor, headingMissing: missing, scrollSeq: this.scrollSeq, sourcesOpen: this.sourcesOpen, confirming: this.confirming, file };
    // The place `wiki.page` covers the whole page, its header too: the wand sits in the header's toolbar.
    return [el("ui-stack", { gap: 0, ...pageMenu(record) }, this.framed(pageHeader(w, record, this), [...notes, ...pageBody(w, state, this), ...this.dialogs(folders)]))];
  }

  private dialogs(folders: string[]): ElementNode[] {
    const out: ElementNode[] = [];
    if (this.settings) out.push(settingsDialog(this.w, this.settings, folders, this.listing?.state === "ok" ? this.listing.rewriteLinks : true, { submit: () => void this.saveSettings(), cancel: () => this.closeSettings() }));
    if (this.source) {
      const form = this.source;
      out.push(
        sourceDialog(this.w, form, {
          submit: () => void this.saveSource(),
          cancel: () => this.closeSource(),
          kind: (kind) => {
            form.kind = kind;
            form.error = null;
            this.render();
          },
        }),
      );
    }
    return out;
  }

  // The actions.

  async refresh(): Promise<void> {
    this.notice = null;
    await this.load();
  }

  openNew(): void {
    this.newForm = { name: "", dir: this.route.kind === "listing" ? this.route.folder : "", description: "", error: null };
    if (this.route.kind !== "listing") navigate({ path: folderPath(this.newForm.dir) });
    this.render();
  }

  /** The New page form with its folder set to `dir`, in the listing shown. */
  private openNewIn(dir: string): void {
    this.newForm = { name: "", dir, description: "", error: null };
    this.render();
  }

  private closeNew(): void {
    this.newForm = null;
    this.render();
  }

  private async submitNew(): Promise<void> {
    const form = this.newForm;
    if (!form) return;
    const w = this.w;
    if (form.name.trim() === "") return this.refuse(form, w.t("nameRequired"));
    const taken = nameTaken(this.docs(), form.name);
    if (taken) return this.refuse(form, w.t("nameTaken", { name: taken.name }));
    const created = await this.backend.create({ name: form.name, dir: form.dir, description: form.description });
    if (!created.ok) return this.refuse(form, created.reason);
    this.newForm = null;
    this.done(w.t("created", { name: created.value.name, file: created.value.page }));
    await this.load();
  }

  private refuse(form: { error: string | null }, reason: string): void {
    form.error = reason;
    announce(reason, { assertive: true });
    this.render();
  }

  private done(text: string): void {
    this.notice = { text, tone: "success" };
    announce(text);
  }

  openSettings(id: string): void {
    const doc = this.docs().find((d) => d.id === id);
    if (!doc) return;
    this.settings = { id, original: doc.name, name: doc.name, description: doc.description, dir: doc.dir, error: null };
    this.render();
  }

  private closeSettings(): void {
    this.settings = null;
    this.render();
  }

  private async saveSettings(): Promise<void> {
    const form = this.settings;
    if (!form) return;
    const w = this.w;
    if (form.name.trim() === "") return this.refuse(form, w.t("nameRequired"));
    const taken = nameTaken(this.docs(), form.name, form.id);
    if (taken) return this.refuse(form, w.t("nameTaken", { name: taken.name }));
    const saved = await this.backend.update(form.id, { name: form.name, description: form.description, dir: form.dir });
    if (!saved.ok) return this.refuse(form, saved.reason);
    this.settings = null;
    this.done(w.t("saved", { file: saved.value.page }));
    if (this.route.kind === "page") navigate({ path: pagePath(form.id), replace: true });
    await this.load();
  }

  askDelete(id: string | null): void {
    this.confirming = id;
    this.render();
  }

  async confirmDelete(id: string): Promise<void> {
    const doc = this.docs().find((d) => d.id === id);
    const removed = await this.backend.remove(id);
    this.confirming = null;
    if (!removed.ok) {
      this.notice = { text: removed.reason, tone: "danger" };
    } else {
      this.done(this.w.t("deleted", { name: doc?.name ?? id }));
      if (this.route.kind === "page") navigate({ path: folderPath(doc?.dir ?? "") });
    }
    await this.load();
  }

  async adopt(path: string): Promise<void> {
    const adopted = await this.backend.adopt(path);
    if (!adopted.ok) this.notice = { text: adopted.reason, tone: "danger" };
    else this.done(this.w.t("adopted", { name: adopted.value.name, folder: adopted.value.dir === "" ? this.w.t("topLevel") : adopted.value.dir, file: adopted.value.page }));
    await this.load();
  }

  askDeleteOrphan(path: string | null): void {
    this.confirmingOrphan = path;
    this.render();
  }

  async confirmDeleteOrphan(path: string): Promise<void> {
    const deleted = await this.backend.deleteOrphan(path);
    this.confirmingOrphan = null;
    if (!deleted.ok) this.notice = { text: deleted.reason, tone: "danger" };
    else this.done(this.w.t("orphanDeleted", { path }));
    await this.load();
  }

  toggleSources(): void {
    this.sourcesOpen = !this.sourcesOpen;
    this.render();
  }

  addSource(): void {
    this.source = emptySource();
    this.render();
  }

  private closeSource(): void {
    this.source = null;
    this.render();
  }

  /**
   * The page's sources as they are now: `update` replaces the whole list, so it is built from a
   * fresh read rather than the copy read when the page opened, which misses what an agent added since.
   */
  private async currentSources(id: string): Promise<Outcome<Source[]>> {
    const fresh = await this.backend.get(id);
    return fresh.ok ? { ok: true, value: fresh.value.sources } : fresh;
  }

  private async saveSource(): Promise<void> {
    const form = this.source;
    const record = this.opened?.record;
    if (!form || !record) return;
    const added = sourceOf(form);
    const sources = await this.currentSources(record.id);
    if (!sources.ok) return this.refuse(form, sources.reason);
    const saved = await this.backend.update(record.id, { sources: [...sources.value, added] });
    if (!saved.ok) return this.refuse(form, saved.reason);
    this.source = null;
    this.sourcesOpen = true;
    await this.load();
  }

  /** Removes the source shown at `index`: found by what it is in a fresh read, so one added meanwhile stays. */
  async removeSource(index: number): Promise<void> {
    const record = this.opened?.record;
    const removed = record?.sources[index];
    if (!record || !removed) return;
    const sources = await this.currentSources(record.id);
    const saved = sources.ok ? await this.backend.update(record.id, { sources: sources.value.filter((s) => !sameSource(s, removed)) }) : sources;
    if (!saved.ok) this.notice = { text: saved.reason, tone: "danger" };
    await this.load();
  }

  /** A relative link in a page: another page of the wiki by its file opens it, at its heading when the link has one. */
  markdownLink(_href: string, path: string | undefined, anchor?: string): void {
    if (path === undefined) return;
    const doc = this.docs().find((d) => d.page.toLowerCase() === path.toLowerCase());
    if (doc) navigate({ path: pagePath(doc.id, anchor) });
  }

  /** Whether the tab has drawn once: a `changed` from the backend before that is not needed. */
  get drawn(): boolean {
    return this.shown;
  }
}
