// The Wiki tab (wiki: Wiki plugin › The tab): holds what is shown (the listing read from the
// backend, the page open, the forms) and draws it again after each change. Its address is the
// view's own part of `/w/<ws>/wiki/…`: nothing for the top listing, `~folder/<a>/<b>` for a folder,
// `<id or name>[/<heading>]` for a page; the hint `?new=1` opens the New page form. It also draws the
// menus a right-click opens on a folder's card or an unlisted page, and does the Settings and Delete
// the shell's menu on a page asks for (`menuAction`). What fails is told in a toast
// (views/failures.ts): a read's place says what is not loaded, a form refused stays open.

import { ROOT_ID, ReadTeller, allFolders, announce, el, findFolder, folderPath, insert, navigate, remove, send, tellWrite, fileLink, type ElementNode, type MutationRecord, type Telling } from "@papote/plugin/view";
import type { DocRecord, Listing, Orphan, Source } from "../shared/types.ts";
import { Backend, type Outcome } from "./data.ts";
import { TOAST, again, notLoadedPage, tell } from "./failures.ts";
import { emptySource, newPageForm, settingsDialog, sourceDialog, sourceOf, type PageForm, type SettingsForm, type SourceForm } from "./forms.ts";
import { FOLDER_SETTING, breadcrumb, folderMenuNode, listingBody, listingHeader, orphanMenuNode, pageMenu, plainHeader, type MenuAt } from "./listing.ts";
import { docTree, findDoc, headings, nameTaken, pagePath, routeOf, sameSource, sourceName, type WikiRoute } from "./model.ts";
import { pageBody, pageHeader, type PageActions } from "./pageView.ts";
import { headingSlug } from "./slug.ts";
import { words, type Words } from "./strings.ts";

/** The longest page name the backend accepts (`Doc::MAX_NAME_LENGTH`). */
const MAX_NAME_LENGTH = 200;

/** A name as a toast shows it: cut after 40 characters, so a long one never fills the toast. */
function shortName(name: string): string {
  const chars = [...name];
  return chars.length > 40 ? `${chars.slice(0, 40).join("")}…` : name;
}

/** The page open: `record` is its last read that worked; `failed`: its last read did not. */
type Opened = { id: string; record: DocRecord | null; failed: boolean };

export class WikiTab implements PageActions {
  private w: Words;
  private backend: Backend;
  private route: WikiRoute = { kind: "listing", folder: "" };
  private listing: Listing | null = null;
  /** Whether the last read of the listing failed: with no listing, its place says so. */
  private unread = false;
  private readonly listRead = new ReadTeller(TOAST.list);
  private readonly pageRead = new ReadTeller(TOAST.page);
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
  /** What the last action came to, said above the listing or the page. */
  private notice: string | null = null;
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
      this.newForm = { name: "", dir: route.kind === "listing" ? route.folder : "", description: "" };
      navigate({ query: {}, replace: true });
    }
  }

  /**
   * Reads the listing, and the page the address names, then draws. A read that fails keeps what was
   * read before, and is told in a toast with Retry. `asked`: by the person (Retry, Refresh), so a
   * failure is told even when it is the same as the last.
   */
  async load(asked = false): Promise<void> {
    const seq = ++this.asked;
    const retry = () => void this.load(true);
    const listed = await this.backend.list();
    // A newer load was asked while this one waited: its answer is the one to show.
    if (seq !== this.asked) return;
    if (listed.ok) this.listing = listed.value;
    this.unread = !listed.ok;
    this.listRead.end(listed.ok ? null : this.w.t("loadFailed", { reason: listed.reason }), asked, again(this.w, retry));
    await this.openPage(seq, asked, retry);
    if (seq !== this.asked) return;
    this.render();
  }

  private docs() {
    return this.listing?.state === "ok" ? this.listing.docs : [];
  }

  private async openPage(seq: number, asked: boolean, retry: () => void): Promise<void> {
    const doc = this.route.kind === "page" ? findDoc(this.docs(), this.route.ref) : undefined;
    if (!doc) {
      this.opened = null;
      this.pageRead.forget();
      return;
    }
    const got = await this.backend.get(doc.id);
    if (seq !== this.asked) return;
    const before = this.opened?.id === doc.id ? this.opened.record : null;
    this.opened = { id: doc.id, record: got.ok ? got.value : before, failed: !got.ok };
    this.pageRead.end(got.ok ? null : this.w.t("pageFailed", { name: doc.name, reason: got.reason }), asked, again(this.w, retry));
  }

  mount(): void {
    this.root = el("ui-stack", { gap: 0 }, this.framed(plainHeader(this.w), [el("ui-spinner", { label: this.w.t("loading") })]));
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
    if (listing === null) return this.framed(plainHeader(w), [this.unread ? notLoadedPage(w, "wikiNotLoaded", () => void this.refresh()) : el("ui-spinner", { label: w.t("loading") })]);
    if (listing.state === "no-folder") {
      const choose = el("ui-link", { href: FOLDER_SETTING }, [w.t("noFolderChoose")]);
      return this.framed(plainHeader(w), [el("ui-empty", { title: w.t("noFolderTitle"), text: w.t("noFolderText"), icon: "folder" }, [choose])]);
    }
    const out: ElementNode[] = [];
    if (this.notice !== null) out.push(el("ui-callout", { tone: "success" }, [this.notice]));
    const tree = docTree(listing.docs, w.locale);
    const folders = allFolders(tree);
    if (this.route.kind === "page") return this.drawPage(this.route, listing.file, folders, out);
    const folder = findFolder(tree, this.route.folder);
    const header = listingHeader(w, this.route.folder, folder ?? null, { refresh: () => void this.refresh(), newPage: () => this.openNew() });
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

  private newPageButton(): ElementNode {
    return el("ui-button", { tone: "primary", icon: "plus" }, [this.w.t("newPage")], { press: () => this.openNew() });
  }

  private allPagesLink(): ElementNode {
    return el("ui-button", {}, [this.w.t("backToAll")], { press: () => navigate({ path: [] }) });
  }

  /** A page: `notes` (the last action's outcome) above its body, under its header. */
  private drawPage(route: Extract<WikiRoute, { kind: "page" }>, file: string, folders: string[], notes: ElementNode[]): ElementNode[] {
    const w = this.w;
    const doc = findDoc(this.docs(), route.ref);
    if (!doc) return this.framed(plainHeader(w), [...notes, el("ui-empty", { title: w.t("noSuchPage", { ref: route.ref }), icon: "file-text" }, [this.allPagesLink()])]);
    const opened = this.opened?.id === doc.id ? this.opened : null;
    if (!opened?.record) {
      const head = el("ui-page-header", { title: doc.name, icon: "file-text" });
      return this.framed(head, [...notes, opened?.failed ? notLoadedPage(w, "pageNotLoaded", () => void this.refresh(), { more: [this.allPagesLink()] }) : el("ui-spinner", { label: w.t("loading") })]);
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
            this.render();
          },
        }),
      );
    }
    return out;
  }

  // The actions. Each write tells its start once it runs on, then its end in the same toast (`tellWrite`).

  async refresh(): Promise<void> {
    this.notice = null;
    await this.load(true);
  }

  openNew(): void {
    this.newForm = { name: "", dir: this.route.kind === "listing" ? this.route.folder : "", description: "" };
    if (this.route.kind !== "listing") navigate({ path: folderPath(this.newForm.dir) });
    this.render();
  }

  /** The New page form with its folder set to `dir`, in the listing shown. */
  private openNewIn(dir: string): void {
    this.newForm = { name: "", dir, description: "" };
    this.render();
  }

  private closeNew(): void {
    this.newForm = null;
    this.render();
  }

  /** Why `name` cannot be a page's (`except`: the page that has it already); null when it can. */
  private nameProblem(name: string, except?: string): string | null {
    if (name.trim() === "") return this.w.t("nameRequired");
    if ([...name.trim()].length > MAX_NAME_LENGTH) return this.w.t("nameTooLong", { max: String(MAX_NAME_LENGTH) });
    const taken = nameTaken(this.docs(), name, except);
    return taken ? this.w.t("nameTaken", { name: taken.name }) : null;
  }

  private async submitNew(): Promise<void> {
    const form = this.newForm;
    if (!form) return;
    const w = this.w;
    const problem = this.nameProblem(form.name);
    if (problem !== null) return tell(w, TOAST.newPage, problem);
    const name = shortName(form.name.trim());
    const telling = tellWrite(TOAST.newPage, w.t("creating", { name }));
    const created = await this.backend.create({ name: form.name, dir: form.dir, description: form.description });
    // Refused: the form stays as it is, with what was typed.
    if (!created.ok) return telling.failed(w.t("createFailed", { name, reason: created.reason }));
    this.newForm = null;
    this.done(telling, w.t("created", { name: created.value.name, file: created.value.page }));
    await this.load();
  }

  /** A write worked: said above the listing or the page, and in the place of its start's toast when that was told. */
  private done(telling: Telling, text: string): void {
    this.notice = text;
    // A toast is read out by itself.
    if (!telling.done(text)) announce(text);
  }

  /** A write asked outside a form was not done: why, in its toast; what an earlier one came to is no longer said. */
  private undone(telling: Telling, text: string): void {
    this.notice = null;
    telling.failed(text);
  }

  openSettings(id: string): void {
    const doc = this.docs().find((d) => d.id === id);
    if (!doc) return;
    this.settings = { id, original: doc.name, name: doc.name, description: doc.description, dir: doc.dir };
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
    const problem = this.nameProblem(form.name, form.id);
    if (problem !== null) return tell(w, TOAST.settings, problem);
    const telling = tellWrite(TOAST.settings, w.t("saving", { name: form.original }));
    const saved = await this.backend.update(form.id, { name: form.name, description: form.description, dir: form.dir });
    if (!saved.ok) return telling.failed(w.t("saveFailed", { name: form.original, reason: saved.reason }));
    this.settings = null;
    this.done(telling, w.t("saved", { file: saved.value.page }));
    if (this.route.kind === "page") navigate({ path: pagePath(form.id), replace: true });
    await this.load();
  }

  askDelete(id: string | null): void {
    this.confirming = id;
    this.render();
  }

  async confirmDelete(id: string): Promise<void> {
    const w = this.w;
    const doc = this.docs().find((d) => d.id === id);
    const name = doc?.name ?? id;
    const telling = tellWrite(TOAST.remove, w.t("deleting", { name }));
    const removed = await this.backend.remove(id);
    this.confirming = null;
    if (removed.ok) {
      this.done(telling, w.t("deleted", { name }));
      if (this.route.kind === "page") navigate({ path: folderPath(doc?.dir ?? "") });
    } else this.undone(telling, w.t("deleteFailed", { name, reason: removed.reason }));
    await this.load();
  }

  async adopt(path: string): Promise<void> {
    const w = this.w;
    const telling = tellWrite(TOAST.adopt, w.t("adopting", { path }));
    const adopted = await this.backend.adopt(path);
    if (adopted.ok) this.done(telling, w.t("adopted", { name: adopted.value.name, folder: adopted.value.dir === "" ? w.t("topLevel") : adopted.value.dir, file: adopted.value.page }));
    else this.undone(telling, w.t("adoptFailed", { path, reason: adopted.reason }));
    await this.load();
  }

  askDeleteOrphan(path: string | null): void {
    this.confirmingOrphan = path;
    this.render();
  }

  async confirmDeleteOrphan(path: string): Promise<void> {
    const w = this.w;
    const telling = tellWrite(TOAST.removeUnlisted, w.t("deleting", { name: path }));
    const deleted = await this.backend.deleteOrphan(path);
    this.confirmingOrphan = null;
    if (deleted.ok) this.done(telling, w.t("orphanDeleted", { path }));
    else this.undone(telling, w.t("deleteFailed", { name: path, reason: deleted.reason }));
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
   * Saves the sources of the page `id` as `change` makes them. `update` replaces the whole list, so
   * it is built from a fresh read rather than the copy read when the page opened, which misses what
   * an agent added since.
   */
  private async changeSources(id: string, change: (sources: Source[]) => Source[]): Promise<Outcome<unknown>> {
    const fresh = await this.backend.get(id);
    return fresh.ok ? this.backend.update(id, { sources: change(fresh.value.sources) }) : fresh;
  }

  private async saveSource(): Promise<void> {
    const form = this.source;
    const record = this.opened?.record;
    if (!form || !record) return;
    const w = this.w;
    const added = sourceOf(form);
    const telling = tellWrite(TOAST.sources, w.t("savingSources", { name: record.name }));
    const saved = await this.changeSources(record.id, (sources) => [...sources, added]);
    if (!saved.ok) return telling.failed(w.t("sourceAddFailed", { reason: saved.reason }));
    this.source = null;
    this.sourcesOpen = true;
    telling.done(w.t("sourcesSaved", { name: record.name }));
    await this.load();
  }

  /** Removes the source shown at `index`: found by what it is in a fresh read, so one added meanwhile stays. */
  async removeSource(index: number): Promise<void> {
    const record = this.opened?.record;
    const removed = record?.sources[index];
    if (!record || !removed) return;
    const w = this.w;
    const telling = tellWrite(TOAST.sources, w.t("savingSources", { name: record.name }));
    const saved = await this.changeSources(record.id, (sources) => sources.filter((s) => !sameSource(s, removed)));
    if (saved.ok) telling.done(w.t("sourcesSaved", { name: record.name }));
    else this.undone(telling, w.t("sourceRemoveFailed", { name: sourceName(removed, 40), reason: saved.reason }));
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
