// What the Wiki tab shows (wiki: Wiki plugin › The tab): the listing read from the backend, the page
// open, the dialogs, and how they are drawn again after each change. Its address is the view's own
// part of `/w/<ws>/wiki/…`: nothing for the top listing, `~folder/<a>/<b>` for a folder,
// `<id or name>[/<heading>]` for a page; the hint `?new=1` opens the New page dialog. It also draws
// the menus a right-click opens on a folder's card or an unlisted page. The acts are WikiTab's
// (views/wikiTab.ts). A read that fails is told in a toast (views/failures.ts), and its place says
// what is not loaded.

import { Localized } from "@papote/plugin-common/localized";
import { ROOT_ID, ReadTeller, allFolders, el, fileLink, findFolder, folderPath, insert, keptState, navigate, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { DocRecord, DocSummary, Listing, Orphan } from "../shared/types.ts";
import { bindLocale } from "./bind.ts";
import type { Backend } from "./data.ts";
import { TOAST, again, notLoadedPage } from "./failures.ts";
import { newPageDialog, pageForm, settingsDialog, sourceDialog, type PageForm, type SettingsForm, type SourceForm } from "./forms.ts";
import { draftOf, formOf } from "./drafts.ts";
import { formDraft, sourcesOpen } from "./kept.ts";
import { FOLDER_SETTING, breadcrumb, folderMenuNode, listingBody, listingHeader, orphanMenuNode, pageMenu, plainHeader, type MenuAt } from "./listing.ts";
import { docTree, findDoc, headings, pagePath, routeOf, type WikiRoute } from "./model.ts";
import { pageBody, pageHeader, type PageActions } from "./pageView.ts";
import { headingSlug } from "./slug.ts";
import type { Words } from "./strings.ts";

/** The page open: `record` is its last read that worked; `failed`: its last read did not. */
type Opened = { id: string; record: DocRecord | null; failed: boolean };

export abstract class WikiView extends Localized<Words, Backend> implements PageActions {
  protected route: WikiRoute = { kind: "listing", folder: "" };
  protected listing: Listing | null = null;
  /** Whether the last read of the listing failed: with no listing, its place says so. */
  private unread = false;
  private readonly listRead = new ReadTeller(TOAST.list);
  private readonly pageRead = new ReadTeller(TOAST.page);
  protected opened: Opened | null = null;
  protected newForm: PageForm | null = null;
  protected settings: SettingsForm | null = null;
  protected source: SourceForm | null = null;
  protected confirming: string | null = null;
  protected confirmingOrphan: string | null = null;
  /** Whether the delete confirmed runs: its dialog is busy, and a second confirm does nothing. */
  protected deleting = false;
  /** The menu a right-click opened on a folder's card or an unlisted page's row, at the point. */
  private menu: { kind: "folder"; path: string; at: MenuAt } | { kind: "orphan"; orphan: Orphan; at: MenuAt } | null = null;
  /** A page's Settings or Delete asked from a menu while another place was shown: done once the page is. */
  private pending: { action: "settings" | "delete"; id: string } | null = null;
  /** Whether a dialog left open before the worker ended was looked for, once the listing was read. */
  private draftTaken = false;
  /** The read of what the view kept (views/kept.ts), once asked: awaited before the first draw. */
  private keptRead: Promise<void> | null = null;
  private scrollSeq = 0;
  private root: ElementNode<"ui-stack"> | null = null;
  private shown = false;
  /** The last load asked: an older one that answers late is dropped. */
  private asked = 0;

  constructor(locale: string) {
    super(locale, bindLocale);
  }

  abstract openSettings(id: string): void;
  abstract askDelete(id: string | null): void;
  abstract confirmDelete(id: string): Promise<void>;
  abstract adopt(path: string): Promise<void>;
  abstract askDeleteOrphan(path: string | null): void;
  abstract confirmDeleteOrphan(path: string): Promise<void>;
  abstract editInFiles(doc: DocSummary): Promise<void>;
  abstract addSource(): void;
  abstract removeSource(index: number): Promise<void>;
  protected abstract submitNew(): Promise<void>;
  protected abstract saveSettings(): Promise<void>;
  protected abstract saveSource(): Promise<void>;

  setLocale(locale: string): void {
    this.rebind(locale);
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
      this.newForm = pageForm(route.kind === "listing" ? route.folder : "");
      this.draftTaken = true;
      navigate({ query: {}, replace: true });
    }
  }

  /** The dialog open, with its text, goes to the kept state; none open: what was kept goes at once. */
  protected keepForm(): void {
    if (!this.draftTaken) return;
    const draft = draftOf({ newForm: this.newForm, settings: this.settings, source: this.source, page: this.opened?.id ?? null });
    if (draft === null) formDraft.clear();
    else formDraft.set(draft);
  }

  /** The dialog left open before the worker ended comes back, once, with what was typed; one for a page gone does not. */
  private takeDraft(): void {
    if (this.draftTaken || this.listing?.state !== "ok") return;
    this.draftTaken = true;
    const draft = formDraft.get();
    const form = draft === null ? null : formOf(draft, this.docs(), this.opened?.id ?? null);
    if (form === null) {
      if (draft !== null) formDraft.clear();
      return;
    }
    this.newForm = form.newForm ?? null;
    this.settings = form.settings ?? null;
    this.source = form.source ?? null;
  }

  /**
   * Reads the listing, and the page the address names, then draws. A read that fails keeps what was
   * read before, and is told in a toast with Retry. `asked`: by the person (Retry, Refresh), so a
   * failure is told even when it is the same as the last.
   */
  async load(asked = false): Promise<void> {
    const seq = ++this.asked;
    const retry = () => void this.load(true);
    // What the view kept (views/kept.ts) is read before the first draw; it never rejects.
    this.keptRead ??= keptState().load();
    await this.keptRead;
    const listed = await this.backend.list();
    // A newer load was asked while this one waited: its answer is the one to show.
    if (seq !== this.asked) return;
    if (listed.ok) this.listing = listed.value;
    this.unread = !listed.ok;
    this.listRead.end(listed.ok ? null : this.w.t("loadFailed", { reason: listed.reason }), asked, again(this.w, retry));
    await this.openPage(seq, asked, retry);
    if (seq !== this.asked) return;
    this.takeDraft();
    this.render();
  }

  protected docs(): DocSummary[] {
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

  /** Whether the tab has drawn once: a `changed` from the backend before that is not needed. */
  get drawn(): boolean {
    return this.shown;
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
    const tree = docTree(listing.docs, w.locale);
    const dialogs = this.dialogs(allFolders(tree));
    if (this.route.kind === "page") return this.drawPage(this.route, listing.file, dialogs);
    const folder = findFolder(tree, this.route.folder);
    const header = listingHeader(w, this.route.folder, folder ?? null, { refresh: () => void this.refresh(), newPage: () => this.openNew() });
    if (!folder) return this.framed(header, [el("ui-empty", { title: w.t("noSuchFolder", { name: this.route.folder }), icon: "folder" }, [this.allPagesLink()]), ...dialogs]);
    const out: ElementNode[] = [breadcrumb(w, this.route.folder, true)];
    if (listing.docs.length === 0 && listing.orphans.length === 0) out.push(el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText"), icon: "file-text" }, [this.newPageButton()]));
    const state = { folder, wikiFolder: listing.folder, file: listing.file, orphans: listing.orphans, confirming: this.confirming, confirmingOrphan: this.confirmingOrphan, busy: this.deleting };
    out.push(...listingBody(w, state, this), ...dialogs);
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

  /** A page: its header, its body, and the dialogs open over it. */
  private drawPage(route: Extract<WikiRoute, { kind: "page" }>, file: string, dialogs: ElementNode[]): ElementNode[] {
    const w = this.w;
    const doc = findDoc(this.docs(), route.ref);
    if (!doc) return this.framed(plainHeader(w), [el("ui-empty", { title: w.t("noSuchPage", { ref: route.ref }), icon: "file-text" }, [this.allPagesLink()]), ...dialogs]);
    const opened = this.opened?.id === doc.id ? this.opened : null;
    if (!opened?.record) {
      const head = el("ui-page-header", { title: doc.name, icon: "file-text" });
      return this.framed(head, [opened?.failed ? notLoadedPage(w, "pageNotLoaded", () => void this.refresh(), { more: [this.allPagesLink()] }) : el("ui-spinner", { label: w.t("loading") }), ...dialogs]);
    }
    const record = opened.record;
    // The address may hold the heading's text (`The restart button`) or its anchor: both give the anchor.
    const anchor = route.heading === null ? null : headingSlug(route.heading, new Map());
    const missing = anchor !== null && !headings(record.documentation).some((h) => h.anchor === anchor);
    const state = { doc: record, heading: route.heading, anchor, headingMissing: missing, scrollSeq: this.scrollSeq, sourcesOpen: sourcesOpen.get(record.id) === true, confirming: this.confirming, busy: this.deleting, file };
    // The place `wiki.page` covers the whole page, its header too: the wand sits at the end of the header's row.
    return [el("ui-stack", { gap: 0, ...pageMenu(record) }, this.framed(pageHeader(w, record, this), [...pageBody(w, state, this), ...dialogs]))];
  }

  private dialogs(folders: string[]): ElementNode[] {
    const w = this.w;
    const out: ElementNode[] = [];
    const redraw = () => this.render();
    const typed = () => this.keepForm();
    if (this.newForm) out.push(newPageDialog(w, this.newForm, folders, { submit: () => void this.submitNew(), cancel: () => this.closeForms(), redraw, typed }));
    if (this.settings) out.push(settingsDialog(w, this.settings, folders, this.listing?.state === "ok" ? this.listing.rewriteLinks : true, { submit: () => void this.saveSettings(), cancel: () => this.closeForms(), redraw, typed }));
    const form = this.source;
    if (form) {
      const kind = (next: SourceForm["kind"]) => {
        form.kind = next;
        form.errors = {};
        this.keepForm();
        this.render();
      };
      out.push(sourceDialog(w, form, { submit: () => void this.saveSource(), cancel: () => this.closeForms(), redraw, typed, kind }));
    }
    return out;
  }

  /** Closes the dialog open (its draft goes); a write it started still ends, and says how in a toast. */
  private closeForms(): void {
    this.newForm = null;
    this.settings = null;
    this.source = null;
    this.keepForm();
    this.render();
  }

  async refresh(): Promise<void> {
    await this.load(true);
  }

  /** New page, in the folder listed. */
  openNew(): void {
    this.openNewIn(this.route.kind === "listing" ? this.route.folder : "");
  }

  /** The New page dialog with its folder set to `dir`. */
  private openNewIn(dir: string): void {
    this.newForm = pageForm(dir);
    this.keepForm();
    this.render();
  }

  /** Opens or closes the Sources of the page open: kept per page. */
  toggleSources(): void {
    const id = this.opened?.id;
    if (id === undefined) return;
    this.setSourcesOpen(id, sourcesOpen.get(id) !== true);
    this.render();
  }

  protected setSourcesOpen(id: string, open: boolean): void {
    if (open) sourcesOpen.set(id, true);
    else sourcesOpen.delete(id);
  }

  /** A relative link in a page: another page of the wiki by its file opens it, at its heading when the link has one. */
  markdownLink(_href: string, path: string | undefined, anchor?: string): void {
    if (path === undefined) return;
    const doc = this.docs().find((d) => d.page.toLowerCase() === path.toLowerCase());
    if (doc) navigate({ path: pagePath(doc.id, anchor) });
  }
}
