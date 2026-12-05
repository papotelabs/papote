// The Mockups tab (wiki: Mockups plugin › The tab): the listing of a folder (its subfolders and
// mockups as cards), or one mockup open as a view: drawn **live** with Papote's own components (the
// `ui` kind), as the **picture** every Markdown document shows, or as its **source** with the block
// that embeds it. Its address is the view's part of `/w/<ws>/mockups/…`: nothing for the top,
// `~folder/<a>/<b>` for a folder, the mockup's id for a mockup; `?new=1` opens New mockup.

import { ROOT_ID, announce, el, insert, navigate, remove, send, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { FENCE_LANGS, fenceOf, parseUi, type Kind } from "../shared/format.ts";
import type { Listing, MockupRecord, MockupSummary } from "../shared/types.ts";
import { Backend } from "./data.ts";
import { moveDialog, newDialog, type MoveForm, type NewForm } from "./forms.ts";
import { liveElement } from "./live.ts";
import { KIND_ICONS, allFolders, countMockups, crumbs, findFolder, findMockup, folderHref, folderPath, folderTree, mockupHref, mockupPath, routeOf, type Folder, type MockupsRoute } from "./model.ts";
import { words, type Words } from "./strings.ts";

type Mode = "live" | "picture" | "source";
type Notice = { text: string; tone: "success" | "danger" };
type Opened = { id: string; record: MockupRecord | null; error: string | null };

/** The menu place this plugin offers on a mockup (plugin.json `offer.mockup`). */
const MOCKUP_MENU = "mockups.mockup";

/** The language a source is shown in as code: never a fence another plugin draws. */
const CODE_LANG: Readonly<Record<Kind, string>> = { ui: "json", wireframe: "text", html: "html" };

function codeBlock(lang: string, text: string): string {
  const longest = Math.max(2, ...[...text.matchAll(/`+/g)].map((m) => m[0].length));
  const fence = "`".repeat(longest + 1);
  const body = text.endsWith("\n") ? text : `${text}\n`;
  return `${fence}${lang}\n${body}${fence}`;
}

export class MockupsTab {
  private w: Words;
  private backend: Backend;
  private route: MockupsRoute = { kind: "listing", folder: "" };
  private listing: Listing | null = null;
  private loadError: string | null = null;
  private opened: Opened | null = null;
  private mode: Mode | null = null;
  private newForm: NewForm | null = null;
  private moveForm: MoveForm | null = null;
  private confirming: string | null = null;
  private notice: Notice | null = null;
  private root: ElementNode<"ui-stack"> | null = null;
  private shown = false;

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
      this.newForm = { name: "", dir: route.kind === "listing" ? route.folder : "", kind: "ui", error: null };
      navigate({ query: {}, replace: true });
    }
  }

  get drawn(): boolean {
    return this.shown;
  }

  private mockups(): MockupSummary[] {
    return this.listing?.state === "ok" ? this.listing.mockups : [];
  }

  async load(): Promise<void> {
    const listed = await this.backend.list();
    this.listing = listed.ok ? listed.value : this.listing;
    this.loadError = listed.ok ? null : listed.reason;
    await this.openMockup();
    this.render();
  }

  private async openMockup(): Promise<void> {
    const found = this.route.kind === "mockup" ? findMockup(this.mockups(), this.route.id) : undefined;
    if (!found) {
      this.opened = null;
      return;
    }
    const got = await this.backend.get(found.id);
    this.opened = { id: found.id, record: got.ok ? got.value : null, error: got.ok ? null : got.reason };
  }

  mount(): void {
    this.root = el("ui-stack", { gap: 3, pad: 3 }, [el("ui-spinner", { label: this.w.t("loading") })]);
    send(insert(ROOT_ID, 0, this.root));
  }

  /** Draws the tab again. The live mockup goes in its own record: a part the shell refuses loses that part only. */
  render(): void {
    if (!this.root) return;
    const late: { into: ElementNode; node: ElementNode } | null = this.liveNode();
    const out: MutationRecord[] = [remove(ROOT_ID, 0)];
    this.root = el("ui-stack", { gap: 3, pad: 3 }, this.draw(late?.into ?? null));
    out.push(insert(ROOT_ID, 0, this.root));
    if (late) out.push(insert(late.into, 0, late.node));
    this.shown = true;
    send(...out);
  }

  private draw(liveBox: ElementNode | null): ElementNode[] {
    const w = this.w;
    const listing = this.listing;
    if (listing === null) return this.loadError === null ? [el("ui-spinner", { label: w.t("loading") })] : [this.failure(w.t("loadFailed", { reason: this.loadError }))];
    if (listing.state === "no-folder") return [el("ui-empty", { title: w.t("noFolderTitle"), text: w.t("noFolderText"), icon: "folder" })];
    const out: ElementNode[] = [];
    if (this.loadError !== null) out.push(this.failure(w.t("loadFailed", { reason: this.loadError })));
    if (this.notice) out.push(el("ui-text", { tone: this.notice.tone }, [this.notice.text]));
    const tree = folderTree(listing.mockups, w.locale);
    const folders = allFolders(tree);
    if (this.route.kind === "mockup") out.push(...this.drawMockup(this.route.id, liveBox));
    else out.push(...this.drawListing(tree, this.route.folder));
    out.push(...this.dialogs(folders));
    return out;
  }

  private failure(text: string): ElementNode {
    return el("ui-stack", { gap: 1 }, [el("ui-text", { tone: "danger" }, [text]), el("ui-row", {}, [el("ui-button", {}, [this.w.t("tryAgain")], { press: () => void this.refresh() })])]);
  }

  private breadcrumb(folder: string, current: boolean): ElementNode {
    const w = this.w;
    const parts = crumbs(folder);
    const crumb = (name: string, path: string, here: boolean): ElementNode =>
      here ? el("ui-text", { emphasis: "low" }, [name]) : el("ui-link", { href: folderHref(path) }, [name]);
    const items: ElementNode[] = [crumb(w.t("allMockups"), "", current && parts.length === 0)];
    parts.forEach((part, i) => {
      items.push(el("ui-text", { emphasis: "low" }, ["›"]), crumb(part.name, part.path, current && i === parts.length - 1));
    });
    return el("ui-row", { gap: 1, wrap: true }, items);
  }

  // The listing.

  private drawListing(tree: Folder, path: string): ElementNode[] {
    const w = this.w;
    const title = path === "" ? w.t("mockups") : (path.split("/").pop() ?? path);
    const head = el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [
      el("ui-heading", { level: 1 }, [title]),
      el("ui-row", { gap: 1, align: "center" }, [el("ui-icon-button", { icon: "refresh-cw", label: w.t("refreshLabel") }, [], { press: () => void this.refresh() }), this.newButton()]),
    ]);
    const folder = findFolder(tree, path);
    if (!folder) return [head, el("ui-empty", { title: w.t("noSuchFolder", { name: path }), icon: "folder" }, [this.allLink()])];
    const out: ElementNode[] = [head, this.breadcrumb(path, true)];
    if (this.mockups().length === 0) out.push(el("ui-empty", { title: w.t("emptyTitle"), text: w.t("emptyText"), icon: "palette" }, [this.newButton()]));
    for (const sub of folder.folders) {
      out.push(
        el("ui-panel", { label: w.t("folderOpen", { name: sub.name }) }, [
          el("ui-row", { gap: 2, pad: 2, align: "center", wrap: true }, [el("ui-badge", { icon: "folder" }, []), el("ui-link", { href: folderHref(sub.path) }, [sub.name]), el("ui-text", { emphasis: "low" }, [w.count(countMockups(sub))])]),
        ]),
      );
    }
    for (const mockup of folder.mockups) out.push(this.card(mockup));
    return out;
  }

  private menuOf(m: MockupSummary): { menu: string; menuContext: Record<string, unknown> } {
    return { menu: MOCKUP_MENU, menuContext: { id: m.id, name: m.name, dir: m.dir, path: m.path, kind: m.kind } };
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
      el("ui-text", { tone: "danger" }, [w.t("deleteAsk", { name: m.name, file: m.path })]),
      el("ui-row", { gap: 2, wrap: true }, [
        el("ui-button", { tone: "danger" }, [w.t("deleteMockup")], { press: () => void this.confirmDelete(m) }),
        el("ui-button", {}, [w.t("keep")], { press: () => this.askDelete(null) }),
      ]),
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

  private drawMockup(id: string, liveBox: ElementNode | null): ElementNode[] {
    const w = this.w;
    const found = findMockup(this.mockups(), id);
    if (!found) return [el("ui-empty", { title: w.t("noSuchMockup", { id }), icon: "palette" }, [this.allLink()])];
    const opened = this.opened?.id === found.id ? this.opened : null;
    if (!opened?.record) return opened?.error ? [this.failure(w.t("mockupFailed", { reason: opened.error })), this.allLink()] : [el("ui-spinner", { label: w.t("loading") })];
    const m = opened.record;
    const mode = this.modeOf(m.kind);
    const options = [...(m.kind === "ui" ? [{ value: "live", label: w.t("live") }] : []), { value: "picture", label: w.t("picture") }, { value: "source", label: w.t("source") }];
    const body: ElementNode[] = [
      el("ui-row", { gap: 2, justify: "between", align: "center", wrap: true }, [this.breadcrumb(m.dir, false), this.tools(m)]),
      el("ui-row", { gap: 2, align: "center", wrap: true }, [el("ui-heading", { level: 1 }, [m.name]), el("ui-badge", { icon: KIND_ICONS[m.kind] }, [w.kind(m.kind)])]),
      ...this.deleteAsk(m),
      el("ui-row", { gap: 2, align: "center", wrap: true }, [
        el("ui-segmented", { label: w.t("showAs"), value: mode, options }, [], { change: ({ value }) => this.setMode(value as Mode) }),
        el("ui-text", { emphasis: "low", size: "small" }, [this.modeNote(mode, m.path)]),
      ]),
    ];
    if (mode === "live") body.push(this.liveFrame(m, liveBox));
    else if (mode === "picture") body.push(el("ui-markdown", { text: fenceOf(m.kind, m.source) }));
    else body.push(...this.sourceView(m));
    return [el("ui-stack", { gap: 2, ...this.menuOf(m) }, body)];
  }

  /** The box the live mockup is put in, by a record of its own (`render`), or why it cannot be drawn. */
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
      el("ui-markdown", { text: codeBlock(CODE_LANG[m.kind], m.source) }),
      el("ui-heading", { level: 2 }, [w.t("embedHeading")]),
      el("ui-text", {}, [w.t("embedText")]),
      el("ui-markdown", { text: codeBlock("markdown", embed) }),
      el("ui-text", { emphasis: "low", size: "small" }, [w.t("linkText", { link: `[${m.name}](mockup:${m.id})` })]),
      el("ui-text", { emphasis: "low", size: "small" }, [`${FENCE_LANGS[m.kind]} · ${m.path}`]),
    ];
  }

  private setMode(mode: Mode): void {
    this.mode = mode;
    this.render();
  }

  // Dialogs and actions.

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
    await this.load();
  }

  openNew(): void {
    this.newForm = { name: "", dir: this.route.kind === "listing" ? this.route.folder : "", kind: "ui", error: null };
    this.render();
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

  private async submitNew(): Promise<void> {
    const form = this.newForm;
    if (!form) return;
    if (form.name.trim() === "") return this.refuse(form, this.w.t("nameRequired"));
    const made = await this.backend.create(form.name.trim(), form.dir.trim(), form.kind);
    if (!made.ok) return this.refuse(form, made.reason);
    this.newForm = null;
    this.done(this.w.t("created", { name: made.value.name, file: made.value.path }));
    navigate({ path: mockupPath(made.value.id) });
  }

  private openMove(m: MockupSummary): void {
    this.moveForm = { id: m.id, original: m.name, name: m.name, dir: m.dir, error: null };
    this.render();
  }

  private async submitMove(): Promise<void> {
    const form = this.moveForm;
    if (!form) return;
    if (form.name.trim() === "") return this.refuse(form, this.w.t("nameRequired"));
    const moved = await this.backend.move(form.id, form.name.trim(), form.dir.trim());
    if (!moved.ok) return this.refuse(form, moved.reason);
    this.moveForm = null;
    this.done(this.w.t("moved", { file: moved.value.path }));
    if (this.route.kind === "mockup") navigate({ path: mockupPath(moved.value.id), replace: true });
    await this.load();
  }

  private askDelete(id: string | null): void {
    this.confirming = id;
    this.render();
  }

  private async confirmDelete(m: MockupSummary): Promise<void> {
    const removed = await this.backend.remove(m.id);
    this.confirming = null;
    if (!removed.ok) this.notice = { text: removed.reason, tone: "danger" };
    else {
      this.done(this.w.t("deleted", { name: m.name }));
      if (this.route.kind === "mockup") navigate({ path: folderPath(m.dir) });
    }
    await this.load();
  }
}
