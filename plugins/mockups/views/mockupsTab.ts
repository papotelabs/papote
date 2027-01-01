// The Mockups tab (wiki: Mockups plugin › The tab): the listing of a folder (its subfolders and
// mockups as cards), or one mockup open as a view, live, as its picture or as its source
// (views/mockupView.ts). Its address is the view's part of `/w/<ws>/mockups/…`: nothing for the top,
// `~folder/<a>/<b>` for a folder, the mockup's id for a mockup; `?new=1` opens New mockup. A read
// that fails is told in a toast (views/failures.ts) and its place says what is not loaded; a name
// that will not do is said under its field, and a write a dialog asked for that the backend refused
// is the dialog's error; a write that worked says so in one success toast.

import { Localized } from "@papote/plugin-common/localized";
import { ROOT_ID, ReadTeller, allFolders, countFolderItems, crumbs, el, findFolder, folderPath, insert, keptState, navigate, remove, send, type ElementNode, type MutationRecord, type Outcome, type ToolbarItem } from "@papote/plugin/view";
import { fenceOf, parseUi } from "../shared/format.ts";
import type { Listing, MockupRecord, MockupSummary } from "../shared/types.ts";
import { bindLocale } from "./bind.ts";
import type { Backend } from "./data.ts";
import { TOAST, again, notLoadedPage, succeeded, tell } from "./failures.ts";
import { draftOf, formOf, keepOf, modeFor } from "./drafts.ts";
import { moveDialog, moveForm, newDialog, newForm, type MoveForm, type NewForm } from "./forms.ts";
import { formDraft, modes } from "./kept.ts";
import { liveElement } from "./live.ts";
import { KIND_ICONS, MAX_NAME, MOCKUP_MENU, findMockup, folderHref, menuContextOf, mockupHref, mockupPath, mockupTree, routeOf, shortName, takenIn, type Folder, type MockupsRoute } from "./model.ts";
import { defaultMode, liveFrame, mockupHeader, modeNote, openAsText, sourceView, type Mode } from "./mockupView.ts";
import type { Words } from "./strings.ts";

/** The mockup open: `record` is its last read that worked; `failed`: its last read did not. */
type Opened = { id: string; record: MockupRecord | null; failed: boolean };

/** A page of the tab: its header, then its body with the tab's padding. */
function framed(header: ElementNode, body: ElementNode[]): [ElementNode, ElementNode] {
  return [header, el("ui-stack", { gap: 3, pad: 3 }, body)];
}

export class MockupsTab extends Localized<Words, Backend> {
  private route: MockupsRoute = { kind: "listing", folder: "" };
  private listing: Listing | null = null;
  /** Whether the last read of the listing failed: with no listing, its place says so. */
  private unread = false;
  private readonly listRead = new ReadTeller(TOAST.list);
  private readonly mockupRead = new ReadTeller(TOAST.mockup);
  private opened: Opened | null = null;
  /** Whether a dialog left open before the worker ended was looked for, once the listing was read. */
  private draftTaken = false;
  /** The read of what the view kept (views/kept.ts), once asked: awaited before the first draw. */
  private keptRead: Promise<void> | null = null;
  private newForm: NewForm | null = null;
  private moveForm: MoveForm | null = null;
  private confirming: string | null = null;
  /** Whether the delete confirmed runs: its dialog is busy, and a second confirm does nothing. */
  private deleting = false;
  private root: ElementNode<"ui-stack"> | null = null;
  private shown = false;
  /** The number of the last load started: an answer of an earlier one is dropped. */
  private loads = 0;

  constructor(locale: string) {
    super(locale, bindLocale);
  }

  setLocale(locale: string): void {
    this.rebind(locale);
    this.render();
  }

  setPlace(path: string[], query: Record<string, string>): void {
    const route = routeOf(path);
    if (JSON.stringify(route) !== JSON.stringify(this.route)) this.confirming = null;
    this.route = route;
    if (query.new === "1") {
      this.newForm = newForm(route.kind === "listing" ? route.folder : "");
      this.draftTaken = true;
      navigate({ query: {}, replace: true });
    }
  }

  /** The dialog open, with its text, goes to the kept state; none open: what was kept goes at once. */
  private keepForm(): void {
    if (!this.draftTaken) return;
    const draft = draftOf(this.newForm, this.moveForm);
    if (draft === null) formDraft.clear();
    else formDraft.set(draft);
  }

  /** The dialog left open before the worker ended comes back, once, with what was typed; a Rename of a mockup gone does not. */
  private takeDraft(): void {
    if (this.draftTaken || this.listing?.state !== "ok") return;
    this.draftTaken = true;
    const draft = formDraft.get();
    const form = draft === null ? null : formOf(draft, this.mockups());
    if (form === null) {
      if (draft !== null) formDraft.clear();
      return;
    }
    this.newForm = form.newForm ?? null;
    this.moveForm = form.moveForm ?? null;
  }

  /** The mode the mockup `m` shows in: the one kept for it, else its kind's. */
  private modeOf(m: MockupSummary): Mode {
    return modeFor(modes.get(m.id), m.kind, defaultMode(m.kind));
  }

  get drawn(): boolean {
    return this.shown;
  }

  private mockups(): MockupSummary[] {
    return this.listing?.state === "ok" ? this.listing.mockups : [];
  }

  /**
   * Reads the listing, then the mockup the route names, and draws. Loads overlap (a navigation
   * during a write's reload): each is numbered, and one overtaken by a later load draws nothing,
   * so an older answer never replaces a newer one. A read that fails keeps what was read before,
   * and is told in a toast with Retry. `asked`: by the person (Retry, Refresh), so a failure is
   * told even when it is the same as the last.
   */
  async load(asked = false): Promise<void> {
    const mine = ++this.loads;
    const retry = () => void this.load(true);
    // What the view kept (views/kept.ts) is read before the first draw; it never rejects.
    this.keptRead ??= keptState().load();
    await this.keptRead;
    const listed = await this.backend.list();
    if (mine !== this.loads) return;
    if (listed.ok) this.listing = listed.value;
    this.unread = !listed.ok;
    this.listRead.end(listed.ok ? null : this.w.t("loadFailed", { reason: listed.reason }), asked, again(this.w, retry));
    await this.openMockup(mine, asked, retry);
    if (mine !== this.loads) return;
    this.takeDraft();
    this.render();
  }

  private async openMockup(mine: number, asked: boolean, retry: () => void): Promise<void> {
    const found = this.route.kind === "mockup" ? findMockup(this.mockups(), this.route.id) : undefined;
    if (!found) {
      this.opened = null;
      this.mockupRead.forget();
      return;
    }
    const got = await this.backend.get(found.id);
    if (mine !== this.loads) return;
    const before = this.opened?.id === found.id ? this.opened.record : null;
    this.opened = { id: found.id, record: got.ok ? got.value : before, failed: !got.ok };
    this.mockupRead.end(got.ok ? null : this.w.t("mockupFailed", { name: found.name, reason: got.reason }), asked, again(this.w, retry));
  }

  mount(): void {
    this.root = el("ui-stack", { gap: 0 }, framed(this.plainHeader(), [el("ui-spinner", { label: this.w.t("loading") })]));
    send(insert(ROOT_ID, 0, this.root));
  }

  /** Draws the tab again. The live mockup goes in its own record: a part the shell refuses loses that part only. */
  render(): void {
    if (!this.root) return;
    const late: { into: ElementNode; node: ElementNode } | null = this.liveNode();
    const out: MutationRecord[] = [remove(ROOT_ID, 0)];
    this.root = el("ui-stack", { gap: 0 }, this.draw(late?.into ?? null));
    out.push(insert(ROOT_ID, 0, this.root));
    if (late) out.push(insert(late.into, 0, late.node));
    this.shown = true;
    send(...out);
  }

  private draw(liveBox: ElementNode | null): ElementNode[] {
    const w = this.w;
    const listing = this.listing;
    if (listing === null) return framed(this.plainHeader(), [this.unread ? notLoadedPage(w, "mockupsNotLoaded", () => void this.refresh()) : el("ui-spinner", { label: w.t("loading") })]);
    if (listing.state === "no-folder") return framed(this.plainHeader(), [el("ui-empty", { title: w.t("noFolderTitle"), text: w.t("noFolderText"), icon: "folder" })]);
    const tree = mockupTree(listing.mockups, w.locale);
    const dialogs = this.dialogs(allFolders(tree));
    if (this.route.kind === "mockup") return this.drawMockup(this.route.id, liveBox, dialogs);
    return this.drawListing(tree, this.route.folder, dialogs);
  }

  /** The header while nothing is listed (loading, not loaded, no folder): Mockups, no actions. */
  private plainHeader(): ElementNode {
    return el("ui-page-header", { title: this.w.t("mockups"), icon: "palette" });
  }

  private breadcrumb(folder: string, current: boolean): ElementNode {
    const w = this.w;
    const items = [{ key: "", label: w.t("allMockups") }, ...crumbs(folder).map((part) => ({ key: part.path, label: part.name }))];
    return el("ui-breadcrumb", { label: w.t("crumbsLabel"), moreLabel: w.t("crumbsMore"), items, current }, [], {
      select: (e) => navigate({ path: folderPath(e.key) }),
    });
  }

  // The listing.

  /** A listing's header: the folder's name (Mockups at the top), its count, Refresh and New mockup. */
  private listingHeader(path: string, folder: Folder | null): ElementNode {
    const w = this.w;
    const title = path === "" ? w.t("mockups") : (path.split("/").pop() ?? path);
    const items: ToolbarItem[] = [
      { key: "refresh", label: w.t("refreshLabel"), icon: "refresh-cw", iconOnly: true, show: "auto" },
      { key: "new", label: w.t("newMockup"), icon: "plus", tone: "primary" },
    ];
    const toolbar = el("ui-page-toolbar", { label: w.t("listingActions"), overflowLabel: w.t("moreActions"), items }, [], {
      press: ({ key }) => (key === "new" ? this.openNew() : void this.refresh()),
    });
    return el("ui-page-header", { title, icon: path === "" ? "palette" : "folder", ...(folder ? { meta: w.count(countFolderItems(folder)) } : {}) }, [toolbar]);
  }

  private drawListing(tree: Folder, path: string, dialogs: ElementNode[]): ElementNode[] {
    const w = this.w;
    const folder = findFolder(tree, path) ?? null;
    const head = this.listingHeader(path, folder);
    if (!folder) return framed(head, [el("ui-empty", { title: w.t("noSuchFolder", { name: path }), icon: "folder" }, [this.allLink()]), ...dialogs]);
    const out: ElementNode[] = [this.breadcrumb(path, true)];
    if (this.mockups().length === 0) out.push(el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText"), icon: "palette" }, [this.newButton()]));
    for (const sub of folder.folders) {
      out.push(
        el("ui-panel", { label: w.t("folderOpen", { name: sub.name }) }, [
          el("ui-row", { gap: 2, pad: 2, align: "center", wrap: true }, [el("ui-badge", { icon: "folder" }, []), el("ui-link", { href: folderHref(sub.path) }, [sub.name]), el("ui-text", { emphasis: "low" }, [w.count(countFolderItems(sub))])]),
        ]),
      );
    }
    for (const mockup of folder.items) out.push(this.card(mockup));
    return framed(head, [...out, ...dialogs]);
  }

  private menuOf(m: MockupSummary): { menu: string; menuContext: Record<string, unknown> } {
    return { menu: MOCKUP_MENU, menuContext: menuContextOf(m) };
  }

  /** Edit in Files, Rename or move and Delete: the row is the wand's slot of the card's place. */
  private tools(m: MockupSummary): ElementNode {
    const w = this.w;
    return el("ui-row", { gap: 1, align: "center", wrap: true, wandSlot: true }, [
      el("ui-button", { icon: "file-pen", size: "small", emphasis: "low", label: w.t("editOf", { name: m.name }) }, [w.t("edit")], { press: () => openAsText(m) }),
      el("ui-icon-button", { icon: "pencil", label: w.t("moveOf", { name: m.name }) }, [], { press: () => this.openMove(m) }),
      el("ui-icon-button", { icon: "trash-2", label: w.t("deleteOf", { name: m.name }), tone: "danger" }, [], { press: () => this.askDelete(m.id) }),
    ]);
  }

  /** Delete X?, what goes and what stays: Cancel / Delete mockup, `busy` while the delete runs. */
  private deleteAsk(m: MockupSummary): ElementNode[] {
    if (this.confirming !== m.id) return [];
    const w = this.w;
    const props = { open: true, title: w.t("deleteTitle", { name: shortName(m.name) }), text: w.t("deleteAsk", { file: m.path }), confirmLabel: w.t("deleteMockup"), cancelLabel: w.t("cancel"), tone: "danger" as const, busy: this.deleting };
    return [el("ui-confirm", props, [], { confirm: () => void this.confirmDelete(m), close: () => this.askDelete(null) })];
  }

  /** A mockup's card: its kind's icon and name, its tools, and its kind in words. */
  private card(m: MockupSummary): ElementNode {
    return el("ui-panel", { label: m.name }, [
      el("ui-stack", { gap: 1, pad: 2, ...this.menuOf(m) }, [
        el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [
          el("ui-row", { gap: 2, align: "center" }, [el("ui-badge", { icon: KIND_ICONS[m.kind] }, []), el("ui-link", { href: mockupHref(m.id) }, [m.name])]),
          this.tools(m),
        ]),
        ...this.deleteAsk(m),
        el("ui-text", { emphasis: "low", size: "small" }, [this.w.kind(m.kind)]),
      ]),
    ]);
  }

  private newButton(): ElementNode {
    return el("ui-button", { tone: "primary", icon: "plus" }, [this.w.t("newMockup")], { press: () => this.openNew() });
  }

  private allLink(): ElementNode {
    return el("ui-button", {}, [this.w.t("backToAll")], { press: () => navigate({ path: [] }) });
  }

  // A mockup open.

  private drawMockup(id: string, liveBox: ElementNode | null, dialogs: ElementNode[]): ElementNode[] {
    const w = this.w;
    const found = findMockup(this.mockups(), id);
    if (!found) return framed(this.plainHeader(), [el("ui-empty", { title: w.t("noSuchMockup", { id }), icon: "palette" }, [this.allLink()]), ...dialogs]);
    const opened = this.opened?.id === found.id ? this.opened : null;
    if (!opened?.record) {
      const head = el("ui-page-header", { title: found.name, icon: KIND_ICONS[found.kind] });
      return framed(head, [opened?.failed ? notLoadedPage(w, "mockupNotLoaded", () => void this.refresh(), { more: [this.allLink()] }) : el("ui-spinner", { label: w.t("loading") }), ...dialogs]);
    }
    const m = opened.record;
    const mode = this.modeOf(m);
    const body: ElementNode[] = [this.breadcrumb(m.dir, false), ...this.deleteAsk(m), ...modeNote(w, mode)];
    if (mode === "live") body.push(liveFrame(w, m, liveBox));
    else if (mode === "picture") body.push(el("ui-markdown", { text: fenceOf(m.kind, m.source), keep: keepOf("picture:", m.id) }));
    else body.push(...sourceView(w, m));
    const header = mockupHeader(w, m, mode, { setMode: (next) => this.setMode(next), move: () => this.openMove(m), remove: () => this.askDelete(m.id) });
    // The place `mockups.mockup` covers the whole view, its header too.
    return [el("ui-stack", { gap: 0, ...this.menuOf(m) }, framed(header, [...body, ...dialogs]))];
  }

  /** The live mockup and the box it goes in, when one is shown. */
  private liveNode(): { into: ElementNode; node: ElementNode } | null {
    const record = this.opened?.record;
    if (!record || this.route.kind !== "mockup" || record.kind !== "ui" || this.modeOf(record) !== "live") return null;
    const parsed = parseUi(record.source);
    if (!parsed.ok) return null;
    return { into: el("ui-stack", { gap: 0 }, []), node: liveElement(parsed.value.root) };
  }

  /** Shows the mockup open in `mode`: kept for it. */
  private setMode(mode: Mode): void {
    const record = this.opened?.record;
    if (!record) return;
    if (mode === defaultMode(record.kind)) modes.delete(record.id);
    else modes.set(record.id, mode);
    this.render();
  }

  // Dialogs and actions.

  private dialogs(folders: string[]): ElementNode[] {
    const out: ElementNode[] = [];
    const redraw = () => this.render();
    const typed = () => this.keepForm();
    const form = this.newForm;
    if (form) {
      const kind = (next: NewForm["kind"]) => {
        form.kind = next;
        this.keepForm();
      };
      out.push(newDialog(this.w, form, folders, { submit: () => void this.submitNew(), cancel: () => this.close(), redraw, typed, kind }));
    }
    if (this.moveForm) out.push(moveDialog(this.w, this.moveForm, folders, { submit: () => void this.submitMove(), cancel: () => this.close(), redraw, typed }));
    return out;
  }

  /** Closes the dialog open: its draft goes. */
  private close(): void {
    this.newForm = null;
    this.moveForm = null;
    this.keepForm();
    this.render();
  }

  async refresh(): Promise<void> {
    await this.load(true);
  }

  openNew(): void {
    this.newForm = newForm(this.route.kind === "listing" ? this.route.folder : "");
    this.keepForm();
    this.render();
  }

  /** What to do about the name of `form` for it to be a mockup's in its folder (`except`: the one renamed); null when it will do. */
  private nameProblem(form: NewForm | MoveForm, except?: string): string | null {
    const w = this.w;
    const name = form.name.trim();
    if (name === "") return w.t("nameRequired");
    if ([...name].length > MAX_NAME) return w.t("nameTooLong", { max: MAX_NAME });
    const taken = takenIn(this.mockups(), form.dir, name, except);
    return taken ? w.t("nameTaken", { name: shortName(taken.name) }) : null;
  }

  /**
   * Runs the write a dialog asked for, unless one runs or the name will not do: `busy` meanwhile, its
   * refusal as the dialog's error with the backend's words as the cause, or in the toast `id` when
   * the dialog was closed meanwhile. Answers the value, or null.
   */
  private async submitting<T>(id: string, form: NewForm | MoveForm, except: string | undefined, write: () => Promise<Outcome<T>>, refused: (reason: string) => string): Promise<T | null> {
    if (form.busy) return null;
    form.nameError = this.nameProblem(form, except);
    form.failure = null;
    form.busy = form.nameError === null;
    this.render();
    if (!form.busy) return null;
    const done = await write();
    form.busy = false;
    if (done.ok) return done.value;
    const text = refused(done.reason);
    if (form === this.newForm || form === this.moveForm) {
      form.failure = { text, cause: done.reason };
      this.render();
    } else tell(this.w, id, text);
    return null;
  }

  private async submitNew(): Promise<void> {
    const form = this.newForm;
    if (!form) return;
    const name = shortName(form.name.trim());
    const made = await this.submitting(TOAST.create, form, undefined, () => this.backend.create(form.name.trim(), form.dir.trim(), form.kind), (reason) => this.w.t("createFailed", { name, reason }));
    if (made === null) return;
    if (this.newForm === form) this.newForm = null;
    this.keepForm();
    succeeded(TOAST.create, this.w.t("created"));
    navigate({ path: mockupPath(made.id) });
  }

  private openMove(m: MockupSummary): void {
    this.moveForm = moveForm(m);
    this.keepForm();
    this.render();
  }

  private async submitMove(): Promise<void> {
    const form = this.moveForm;
    if (!form) return;
    const name = shortName(form.original);
    const moved = await this.submitting(TOAST.move, form, form.id, () => this.backend.move(form.id, form.name.trim(), form.dir.trim()), (reason) => this.w.t("saveFailed", { name, reason }));
    if (moved === null) return;
    if (this.moveForm === form) this.moveForm = null;
    this.keepForm();
    succeeded(TOAST.move, this.w.t("moved"));
    if (this.route.kind === "mockup") navigate({ path: mockupPath(moved.id), replace: true });
    await this.load();
  }

  private askDelete(id: string | null): void {
    if (this.deleting) return;
    this.confirming = id;
    this.render();
  }

  private async confirmDelete(m: MockupSummary): Promise<void> {
    if (this.deleting) return;
    const w = this.w;
    const name = shortName(m.name);
    this.deleting = true;
    this.render();
    const removed = await this.backend.remove(m.id);
    this.deleting = false;
    this.confirming = null;
    if (removed.ok) {
      succeeded(TOAST.remove, w.t("deleted", { name }));
      if (this.route.kind === "mockup") navigate({ path: folderPath(m.dir) });
    } else tell(w, TOAST.remove, w.t("deleteFailed", { name, reason: removed.reason }));
    await this.load();
  }
}
