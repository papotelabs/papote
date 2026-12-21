// The Mockups tab (wiki: Mockups plugin › The tab): the listing of a folder (its subfolders and
// mockups as cards), or one mockup open as a view: drawn **live** with Papote's own components (the
// `ui` kind), as the **picture** every Markdown document shows, or as its **source** with the block
// that embeds it. Its address is the view's part of `/w/<ws>/mockups/…`: nothing for the top,
// `~folder/<a>/<b>` for a folder, the mockup's id for a mockup; `?new=1` opens New mockup. What
// fails is told in a toast (views/failures.ts): a read's place says what is not loaded, a dialog
// refused stays open.

import { ROOT_ID, ReadTeller, allFolders, announce, countFolderItems, crumbs, el, fileLink, findFolder, folderPath, insert, navigate, remove, send, tellWrite, type ElementNode, type MutationRecord, type Telling, type ToolbarItem } from "@papote/plugin/view";
import { FENCE_LANGS, fence, fenceOf, markdownLink, parseUi, type Kind } from "../shared/format.ts";
import type { Listing, MockupRecord, MockupSummary } from "../shared/types.ts";
import { Backend } from "./data.ts";
import { TOAST, again, notLoadedPage, tell } from "./failures.ts";
import { moveDialog, newDialog, type MoveForm, type NewForm } from "./forms.ts";
import { liveElement } from "./live.ts";
import { KIND_ICONS, MOCKUP_MENU, findMockup, folderHref, menuContextOf, mockupHref, mockupPath, mockupTree, routeOf, type Folder, type MockupsRoute } from "./model.ts";
import { words, type Words } from "./strings.ts";

type Mode = "live" | "picture" | "source";
/** The mockup open: `record` is its last read that worked; `failed`: its last read did not. */
type Opened = { id: string; record: MockupRecord | null; failed: boolean };

/** The language a source is shown in as code: never a fence another plugin draws. */
const CODE_LANG: Readonly<Record<Kind, string>> = { ui: "json", wireframe: "text", html: "html" };

/** A page of the tab: its header, then its body with the tab's padding. */
function framed(header: ElementNode, body: ElementNode[]): [ElementNode, ElementNode] {
  return [header, el("ui-stack", { gap: 3, pad: 3 }, body)];
}

export class MockupsTab {
  private w: Words;
  private backend: Backend;
  private route: MockupsRoute = { kind: "listing", folder: "" };
  private listing: Listing | null = null;
  /** Whether the last read of the listing failed: with no listing, its place says so. */
  private unread = false;
  private readonly listRead = new ReadTeller(TOAST.list);
  private readonly mockupRead = new ReadTeller(TOAST.mockup);
  private opened: Opened | null = null;
  private mode: Mode | null = null;
  private newForm: NewForm | null = null;
  private moveForm: MoveForm | null = null;
  private confirming: string | null = null;
  /** What the last action came to, said above the listing or the mockup. */
  private notice: string | null = null;
  private root: ElementNode<"ui-stack"> | null = null;
  private shown = false;
  /** The number of the last load started: an answer of an earlier one is dropped. */
  private loads = 0;

  constructor(locale: string) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.render();
  }

  setPlace(path: string[], query: Record<string, string>): void {
    const route = routeOf(path);
    if (JSON.stringify(route) !== JSON.stringify(this.route)) {
      this.confirming = null;
      this.notice = null;
      this.mode = null;
    }
    this.route = route;
    if (query.new === "1") {
      this.newForm = { name: "", dir: route.kind === "listing" ? route.folder : "", kind: "ui" };
      navigate({ query: {}, replace: true });
    }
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
    const listed = await this.backend.list();
    if (mine !== this.loads) return;
    if (listed.ok) this.listing = listed.value;
    this.unread = !listed.ok;
    this.listRead.end(listed.ok ? null : this.w.t("loadFailed", { reason: listed.reason }), asked, again(this.w, retry));
    await this.openMockup(mine, asked, retry);
    if (mine !== this.loads) return;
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
    const notes: ElementNode[] = [];
    if (this.notice !== null) notes.push(el("ui-callout", { tone: "success" }, [this.notice]));
    const tree = mockupTree(listing.mockups, w.locale);
    const dialogs = this.dialogs(allFolders(tree));
    if (this.route.kind === "mockup") return this.drawMockup(this.route.id, liveBox, notes, dialogs);
    return this.drawListing(tree, this.route.folder, notes, dialogs);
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

  private drawListing(tree: Folder, path: string, notes: ElementNode[], dialogs: ElementNode[]): ElementNode[] {
    const w = this.w;
    const folder = findFolder(tree, path) ?? null;
    const head = this.listingHeader(path, folder);
    if (!folder) return framed(head, [...notes, el("ui-empty", { title: w.t("noSuchFolder", { name: path }), icon: "folder" }, [this.allLink()]), ...dialogs]);
    const out: ElementNode[] = [...notes, this.breadcrumb(path, true)];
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

  private tools(m: MockupSummary): ElementNode {
    const w = this.w;
    return el("ui-row", { gap: 1, align: "center", wrap: true, wandSlot: true }, [
      el("ui-link", { href: `file:${m.path}` }, [w.t("edit")]),
      el("ui-icon-button", { icon: "pencil", label: w.t("moveOf", { name: m.name }) }, [], { press: () => this.openMove(m) }),
      el("ui-icon-button", { icon: "trash-2", label: w.t("deleteOf", { name: m.name }), tone: "danger" }, [], { press: () => this.askDelete(m.id) }),
    ]);
  }

  private deleteAsk(m: MockupSummary): ElementNode[] {
    if (this.confirming !== m.id) return [];
    const w = this.w;
    return [
      el(
        "ui-confirm",
        { open: true, title: w.t("deleteMockup"), confirmLabel: w.t("deleteMockup"), cancelLabel: w.t("keep"), tone: "danger" },
        [el("ui-text", {}, [w.t("deleteAsk", { name: m.name, file: m.path })])],
        { confirm: () => void this.confirmDelete(m), close: () => this.askDelete(null) },
      ),
    ];
  }

  private card(m: MockupSummary): ElementNode {
    return el("ui-panel", { label: m.name }, [
      el("ui-stack", { gap: 1, pad: 2, ...this.menuOf(m) }, [
        el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [
          el("ui-row", { gap: 2, align: "center" }, [el("ui-badge", { icon: KIND_ICONS[m.kind] }, [this.w.kind(m.kind)]), el("ui-link", { href: mockupHref(m.id) }, [m.name])]),
          this.tools(m),
        ]),
        ...this.deleteAsk(m),
        el("ui-text", { emphasis: "low", size: "small" }, [m.path]),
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

  private modeOf(kind: Kind): Mode {
    return this.mode ?? (kind === "ui" ? "live" : "picture");
  }

  /** The small print beside the mode switch: what the mode shows, or the file for the source. */
  private modeNote(mode: Mode, path: string): string {
    if (mode === "live") return this.w.t("liveNote");
    return mode === "picture" ? this.w.t("pictureNote") : path;
  }

  /**
   * An open mockup's header: its name, kind and what the mode shows; the mode switch, and Edit,
   * Rename or move and Delete. The wand of the place `mockups.mockup` around the view is drawn in
   * the toolbar's slot, beside the tools.
   */
  private mockupHeader(m: MockupRecord, mode: Mode): ElementNode {
    const w = this.w;
    const options = [...(m.kind === "ui" ? [{ value: "live", label: w.t("live") }] : []), { value: "picture", label: w.t("picture") }, { value: "source", label: w.t("source") }];
    const items: ToolbarItem[] = [
      { key: "edit", label: w.t("edit"), icon: "file-pen", show: "auto" },
      { key: "move", label: w.t("moveOf", { name: m.name }), icon: "pencil", iconOnly: true, show: "auto" },
      { key: "delete", label: w.t("deleteOf", { name: m.name }), icon: "trash-2", tone: "danger", iconOnly: true },
    ];
    const act: Record<string, () => void> = {
      edit: () => navigate(fileLink(m.path)),
      move: () => this.openMove(m),
      delete: () => this.askDelete(m.id),
    };
    const toolbar = el(
      "ui-page-toolbar",
      { label: w.t("mockupActions", { name: m.name }), overflowLabel: w.t("moreActions"), items },
      [el("ui-segmented", { label: w.t("showAs"), value: mode, options }, [], { change: ({ value }) => this.setMode(value as Mode) }), el("ui-row", { gap: 0, wandSlot: true })],
      { press: ({ key }) => act[key]?.() },
    );
    return el("ui-page-header", { title: m.name, icon: KIND_ICONS[m.kind], badge: { label: w.kind(m.kind) }, meta: this.modeNote(mode, m.path) }, [toolbar]);
  }

  private drawMockup(id: string, liveBox: ElementNode | null, notes: ElementNode[], dialogs: ElementNode[]): ElementNode[] {
    const w = this.w;
    const found = findMockup(this.mockups(), id);
    if (!found) return framed(this.plainHeader(), [...notes, el("ui-empty", { title: w.t("noSuchMockup", { id }), icon: "palette" }, [this.allLink()]), ...dialogs]);
    const opened = this.opened?.id === found.id ? this.opened : null;
    if (!opened?.record) {
      const head = el("ui-page-header", { title: found.name, icon: KIND_ICONS[found.kind] });
      return framed(head, [...notes, opened?.failed ? notLoadedPage(w, "mockupNotLoaded", () => void this.refresh(), { more: [this.allLink()] }) : el("ui-spinner", { label: w.t("loading") }), ...dialogs]);
    }
    const m = opened.record;
    const mode = this.modeOf(m.kind);
    const body: ElementNode[] = [...notes, this.breadcrumb(m.dir, false), ...this.deleteAsk(m)];
    if (mode === "live") body.push(this.liveFrame(m, liveBox));
    else if (mode === "picture") body.push(el("ui-markdown", { text: fenceOf(m.kind, m.source) }));
    else body.push(...this.sourceView(m));
    const [header, padded] = framed(this.mockupHeader(m, mode), [...body, ...dialogs]);
    // A live mockup may hold what makes the tab fill its height (a Markdown text, a list): every
    // stack and panel on the page would then grow, the breadcrumb and the mockup sharing the height
    // and the mockup clipped. In a scroll box each keeps its own height, and the page scrolls.
    const page = mode === "live" ? el("ui-scroll", { label: w.t("liveScrolled", { name: m.name }) }, [padded]) : padded;
    // The place `mockups.mockup` covers the whole view, its header too.
    return [el("ui-stack", { gap: 0, ...this.menuOf(m) }, [header, page])];
  }

  /**
   * The box the live mockup is put in, by a record of its own (`render`), or why it cannot be
   * drawn: what the mockup's source is (not valid for the `ui` kind), with the reader's words to
   * fix it by. A state of the view's subject, not a failed call: it stays on screen, and no read
   * made again changes it.
   */
  private liveFrame(m: MockupRecord, liveBox: ElementNode | null): ElementNode {
    const parsed = parseUi(m.source);
    if (!parsed.ok) return el("ui-panel", { tone: "danger" }, [el("ui-text", {}, [this.w.t("liveFailed", { reason: parsed.message })])]);
    return el("ui-panel", { label: m.name }, liveBox ? [liveBox] : []);
  }

  /** The live mockup and the box it goes in, when one is shown. */
  private liveNode(): { into: ElementNode; node: ElementNode } | null {
    const record = this.opened?.record;
    if (!record || this.route.kind !== "mockup" || record.kind !== "ui" || this.modeOf(record.kind) !== "live") return null;
    const parsed = parseUi(record.source);
    if (!parsed.ok) return null;
    return { into: el("ui-stack", { gap: 0 }, []), node: liveElement(parsed.value.root) };
  }

  private sourceView(m: MockupRecord): ElementNode[] {
    const w = this.w;
    const embed = fenceOf(m.kind, m.source);
    return [
      el("ui-markdown", { text: fence(CODE_LANG[m.kind], m.source) }),
      el("ui-heading", { level: 3 }, [w.t("embedHeading")]),
      el("ui-text", {}, [w.t("embedText")]),
      el("ui-code-block", { text: embed, language: "markdown", label: w.t("embedHeading"), copyLabel: w.t("copyEmbed"), copiedLabel: w.t("copied") }),
      el("ui-text", { emphasis: "low", size: "small" }, [w.t("linkText", { link: markdownLink(m.name, m.id) })]),
      el("ui-text", { emphasis: "low", size: "small" }, [`${FENCE_LANGS[m.kind]} · ${m.path}`]),
    ];
  }

  private setMode(mode: Mode): void {
    this.mode = mode;
    this.render();
  }

  // Dialogs and actions. Each write tells its start once it runs on, then its end in the same toast (`tellWrite`).

  private dialogs(folders: string[]): ElementNode[] {
    const out: ElementNode[] = [];
    const newForm = this.newForm;
    if (newForm) {
      out.push(newDialog(this.w, newForm, folders, {
        submit: () => void this.submitNew(),
        cancel: () => this.close(),
        kind: (kind) => {
          newForm.kind = kind;
        },
      }));
    }
    if (this.moveForm) out.push(moveDialog(this.w, this.moveForm, folders, { submit: () => void this.submitMove(), cancel: () => this.close() }));
    return out;
  }

  private close(): void {
    this.newForm = null;
    this.moveForm = null;
    this.render();
  }

  async refresh(): Promise<void> {
    this.notice = null;
    await this.load(true);
  }

  openNew(): void {
    this.newForm = { name: "", dir: this.route.kind === "listing" ? this.route.folder : "", kind: "ui" };
    this.render();
  }

  /** A write worked: said above the listing or the mockup, and in the place of its start's toast when that was told. */
  private done(telling: Telling, text: string): void {
    this.notice = text;
    // A toast is read out by itself.
    if (!telling.done(text)) announce(text);
  }

  private async submitNew(): Promise<void> {
    const form = this.newForm;
    if (!form) return;
    const w = this.w;
    const name = form.name.trim();
    // Refused: the dialog stays as it is, with what was typed.
    if (name === "") return tell(w, TOAST.create, w.t("nameRequired"));
    const telling = tellWrite(TOAST.create, w.t("creating", { name }));
    const made = await this.backend.create(name, form.dir.trim(), form.kind);
    if (!made.ok) return telling.failed(w.t("createFailed", { name, reason: made.reason }));
    this.newForm = null;
    this.done(telling, w.t("created", { name: made.value.name, file: made.value.path }));
    navigate({ path: mockupPath(made.value.id) });
  }

  private openMove(m: MockupSummary): void {
    this.moveForm = { id: m.id, original: m.name, name: m.name, dir: m.dir };
    this.render();
  }

  private async submitMove(): Promise<void> {
    const form = this.moveForm;
    if (!form) return;
    const w = this.w;
    if (form.name.trim() === "") return tell(w, TOAST.move, w.t("nameRequired"));
    const telling = tellWrite(TOAST.move, w.t("saving", { name: form.original }));
    const moved = await this.backend.move(form.id, form.name.trim(), form.dir.trim());
    if (!moved.ok) return telling.failed(w.t("saveFailed", { name: form.original, reason: moved.reason }));
    this.moveForm = null;
    this.done(telling, w.t("moved", { file: moved.value.path }));
    if (this.route.kind === "mockup") navigate({ path: mockupPath(moved.value.id), replace: true });
    await this.load();
  }

  private askDelete(id: string | null): void {
    this.confirming = id;
    this.render();
  }

  private async confirmDelete(m: MockupSummary): Promise<void> {
    const w = this.w;
    const telling = tellWrite(TOAST.remove, w.t("deleting", { name: m.name }));
    const removed = await this.backend.remove(m.id);
    this.confirming = null;
    if (removed.ok) {
      this.done(telling, w.t("deleted", { name: m.name }));
      if (this.route.kind === "mockup") navigate({ path: folderPath(m.dir) });
    } else {
      // Not done: why, in its toast; what an earlier action came to is no longer said.
      this.notice = null;
      telling.failed(w.t("deleteFailed", { name: m.name, reason: removed.reason }));
    }
    await this.load();
  }
}
