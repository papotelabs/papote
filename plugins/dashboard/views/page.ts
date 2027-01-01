// The Dashboard tab's page (wiki: Dashboard plugin): the header (bar.ts), then the grid of the
// shown dashboard and the overlays (one at a time). It holds what is shown, turns the person's actions
// into layout changes with the ported placing functions, sends them with the version read, and
// draws again after each answer and each `changed` event from the backend. What failed is told in
// a toast, never drawn (views/failures.ts): a page that could not be read says so, with Retry.

import { ROOT_ID, announce, el, insert, navigate, remove, send, toast, workspaceLink, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { NoRoom, emptySlots, movePanel, placeOf, placePanel, placed, removePanel, resizePanel, type EmptySlot, type Height, type Placed } from "../shared/layout.ts";
import { NOTE, OWN, asHashes, configBytes, type DashboardData, type PanelData } from "../shared/types.ts";
import { Bar } from "./bar.ts";
import { ChooserPlace, type ChooserState } from "./chooserPlace.ts";
import { feed } from "./convFeed.ts";
import { Data, type Outcome } from "./data.ts";
import { confirmDialog, detailsDialog, panelMenu } from "./dialogs.ts";
import { drafts, forgetGone } from "./drafts.ts";
import { moved, readMove, readResize, resized } from "./drop.ts";
import { TOAST, automationToast, followReads, notLoadedPage, refusal, slowSave, tell, tellSave } from "./failures.ts";
import { Grid, slotKey, type GridHost } from "./grid.ts";
import { Local } from "./local.ts";
import { deleteCounts, deleteWords, heightWord, newId, panelState, removeAsks, removeOnly, reordered, startingConfig, widthWord, type Choice } from "./model.ts";
import { words, type Key, type Words } from "./strings.ts";

export class Page {
  w: Words;
  readonly data = new Data();
  readonly local = new Local();
  private narrow: boolean;
  private path: string[] = [];
  private root: ElementNode<"ui-stack"> | null = null;
  private main!: ElementNode<"ui-stack">;
  private overlays!: ElementNode<"ui-stack">;
  private bar!: Bar;
  private grid: Grid | null = null;
  private gridOf = "";
  /** The one overlay shown; `chooser` is set when it is the chooser, with what it was built from; `details`: the details dialog, whose draft goes when it closes. */
  private overlay: { node: ElementNode; chooser: ChooserState | null; details?: boolean } | null = null;
  private readonly chooser = new ChooserPlace({
    words: () => this.w,
    data: this.data,
    narrow: () => this.narrow,
    current: () => this.current(),
    shown: () => this.overlay?.chooser ?? null,
    swap: (node, state) => this.swapOverlay(node, state),
    add: (at, slot, c) => void this.add(at, slot, c),
    close: () => this.closeOverlay(),
    relist: () => void this.relist(true),
  });
  private mainKey = "";
  private mainCount = 0;
  /** An empty dashboard's Add a panel button, while it is drawn: the chooser's anchor there. */
  private emptyAdd: ElementNode<"ui-button"> | null = null;
  /** A Note just added: it opens on its text. */
  private open: string | null = null;
  /** The panel just moved, kept in the tree by the next draw (the keyboard's focus, a lent worker). */
  private keep: string | null = null;

  constructor(locale: string, size: string) {
    this.w = words(locale);
    this.narrow = size === "compact";
    this.data.onFailure = (what, reason) => {
      if (what === "list") tell(this.w, TOAST.list, this.w.t("listFailed", { reason }), () => void this.relist(true));
      else tell(this.w, TOAST.read, this.w.t(what === "unreadable" ? "unreadable" : "readFailed", { reason }), () => void this.reload(true));
    };
    followReads(() => this.w, this.local, feed);
  }

  /** Builds the page anew (first draw, or another locale). */
  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.main = el("ui-stack", { gap: 2 });
    this.overlays = el("ui-stack", {});
    this.overlay = null;
    this.grid?.dispose();
    this.grid = null;
    this.gridOf = "";
    this.mainKey = "";
    this.mainCount = 0;
    this.emptyAdd = null;
    this.bar = new Bar({
      w: this.w,
      select: (id) => this.go(id),
      create: () => void this.create(),
      move: (id, to, byKey) => void this.reorder(id, to, byKey),
      openDetails: () => this.openDetails(),
      openDelete: () => this.openDelete(),
      addPanel: () => this.addPanelCommand(),
    });
    // The header pads itself; the grid and the overlays sit in the padded body under it.
    this.root = el("ui-stack", { gap: 0 }, [this.bar.node, el("ui-stack", { gap: 3, pad: 3 }, [this.main, this.overlays])]);
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out, ...this.draw());
  }

  setEnvironment(locale: string, size: string): void {
    const narrow = size === "compact";
    const relocale = words(locale).locale !== this.w.locale;
    this.narrow = narrow;
    if (relocale) {
      this.w = words(locale);
      this.mount();
    } else {
      this.render();
    }
  }

  setPath(path: string[]): void {
    if (path.join("/") !== this.path.join("/")) this.closeOverlay();
    this.path = path;
  }

  /** Reads the file and the lent panels, then draws; the details dialog left open with something typed comes back on its dashboard. */
  async load(): Promise<void> {
    await Promise.all([this.data.read(), this.data.readList()]);
    this.forget();
    this.render();
    const left = drafts().details.get();
    if (left !== null && left.dashboard === this.current()?.id) this.openDetails(left);
    else drafts().details.clear();
  }

  /** Reads the file again and draws it; `asked`: by the person (Retry), so a failure is told again. */
  async reload(asked = false): Promise<void> {
    await this.data.read(asked);
    this.forget();
    this.render();
  }

  /** The drafts of panels and dashboards gone are dropped, once the file was read. */
  private forget(): void {
    if (this.data.answer !== null && !this.data.unreadable) forgetGone(this.data.dashboards);
  }

  async relist(asked = false): Promise<void> {
    await this.data.readList(asked);
    this.render();
  }

  render(): void {
    if (this.root) send(...this.draw());
  }

  /** The shown dashboard: the path's, else the first; `null` when the path names none. */
  current(): DashboardData | null {
    const all = this.data.dashboards;
    const id = this.path[0];
    if (id === undefined) return all[0] ?? null;
    return all.find((d) => d.id === id) ?? null;
  }

  private readonly placedPanels = (d: DashboardData): Placed<PanelData>[] => placed(d.panels);

  private draw(): MutationRecord[] {
    const a = this.data.answer;
    const d = this.current();
    const out: MutationRecord[] = this.bar.render({
      dashboards: this.data.dashboards,
      current: d?.id ?? "",
      writable: this.data.writable,
      atLimit: this.data.dashboards.length >= this.data.limits.maxDashboards,
      panels: d === null ? null : d.panels.length,
    });
    const retry = () => void this.reload(true);
    // Why is a toast (`data.onFailure`): here, what is missing. A read that fails later keeps the page.
    if (a === null && this.data.readError !== null) return [...out, ...this.setMain("unloaded", () => [notLoadedPage(this.w, "missingDashboards", retry)])];
    if (a === null) return [...out, ...this.setMain("wait", () => [el("ui-spinner", { label: this.w.t("loading") })])];
    if (this.data.unreadable) {
      const folder = () => el("ui-link", { href: workspaceLink(["files", ".papote", "dashboard"]) }, [this.w.t("openFolder")]);
      return [...out, ...this.setMain("unreadable", () => [notLoadedPage(this.w, "missingDashboards", retry, { hint: this.w.t("unreadableHint"), more: [folder()] })])];
    }
    if (d === null) {
      return [
        ...out,
        ...this.setMain("none", () => [
          el("ui-empty", { title: this.w.t("noSuchTitle"), text: this.w.t("noSuchText"), icon: "circle-help" }, [el("ui-button", { tone: "primary" }, [this.w.t("openFirst")], { press: () => this.go(null) })]),
        ]),
      ];
    }
    const panels = this.placedPanels(d);
    if (panels.length === 0) {
      // An empty dashboard: what a panel is, and the one button that adds the first (wiki: Patterns › Whole-tab states).
      const empty = () => {
        this.emptyAdd = el("ui-button", { tone: "primary", icon: "plus" }, [this.w.t("addPanel")], { press: () => this.addPanelCommand() });
        return [el("ui-empty", { title: this.w.t("emptyTitle"), text: this.w.t("firstRun"), icon: "layout-dashboard" }, this.data.writable ? [this.emptyAdd] : [])];
      };
      return [...out, ...this.setMain(`empty:${d.id}:${this.data.writable}`, empty), ...this.chooser.refresh()];
    }
    if (this.gridOf !== d.id || !this.grid) {
      const grid = new Grid(
        {
          ...this.hostBase(),
          openChooser: (slot, anchor) => this.openChooser(slot, anchor),
          moved: (p) => this.dropped(p, readMove, moved),
          resized: (p) => this.dropped(p, readResize, resized),
        },
        d.name,
      );
      out.push(...this.setMain(`grid:${d.id}`, () => [grid.node], true));
      this.grid = grid;
      this.gridOf = d.id;
    }
    const states = new Map(panels.map((p) => [p.id, panelState(p, this.data.list)]));
    const slots = this.data.writable ? emptySlots(panels, this.narrow) : [];
    // `fold` as the page is narrow: the grid, a little narrower than the page, would else fold before it.
    out.push(...this.grid.render({ name: d.name, panels, states, slots, open: this.open, editable: this.data.writable && !this.narrow, fold: this.narrow, keep: this.keep }));
    this.open = null;
    this.keep = null;
    out.push(...this.chooser.refresh());
    return out;
  }

  /** Replaces the main area's content when `key` changes. */
  private setMain(key: string, build: () => ElementNode[], force = false): MutationRecord[] {
    if (this.mainKey === key && !force) return [];
    const out: MutationRecord[] = [];
    for (let i = this.mainCount - 1; i >= 0; i -= 1) out.push(remove(this.main, i));
    this.mainKey = key;
    this.emptyAdd = null;
    this.grid?.dispose();
    this.grid = null;
    this.gridOf = "";
    const nodes = build();
    nodes.forEach((n, i) => out.push(insert(this.main, i, n)));
    this.mainCount = nodes.length;
    return out;
  }

  private hostBase() {
    return {
      w: this.w,
      data: this.data,
      local: this.local,
      reload: () => void this.reload(),
      relist: () => void this.relist(true),
      dashboardId: () => this.current()?.id ?? "",
      openMenu: (p: PanelData, where: { anchor: string } | { at: { x: number; y: number } }) => this.openMenu(p, where),
      savePanel: (id: string, change: { config: Record<string, unknown>; title?: string }, what?: Key | null) => this.savePanel(id, change, what),
      todo: async (op: "add" | "set" | "remove" | "clear-done", args: Record<string, unknown>) => (await this.write(this.data.todo(op, args), "todosFailed")).ok,
    };
  }

  // ---- Overlays ----

  /** The records that put `node` in the overlay place, in front of any other overlay. */
  private swapOverlay(node: ElementNode, chooser: ChooserState | null = null): MutationRecord[] {
    const out: MutationRecord[] = [];
    if (this.overlay) out.push(remove(this.overlays, 0));
    if (this.overlay?.details) drafts().details.clear();
    this.overlay = { node, chooser };
    out.push(insert(this.overlays, 0, node));
    return out;
  }

  private showOverlay(node: ElementNode): void {
    send(...this.swapOverlay(node));
  }

  /** Closes the overlay; the details dialog closed (Cancel, saved, the dashboard left) drops what was typed in it. */
  private closeOverlay(): void {
    if (!this.overlay) return;
    if (this.overlay.details) drafts().details.clear();
    this.overlay = null;
    send(remove(this.overlays, 0));
  }

  private openMenu(p: PanelData, where: { anchor: string } | { at: { x: number; y: number } }): void {
    const d = this.current();
    if (!d || !this.data.writable) return;
    const panels = this.placedPanels(d);
    const state = panelState(p, this.data.list);
    const at = d.id;
    const frame = this.grid?.frame(p.id);
    this.showOverlay(
      panelMenu(this.w, p, where, { at: placeOf(panels, p.id), count: panels.length }, removeOnly(state), {
        width: (width) => this.change(at, p.id, (now) => resizePanel(now, p.id, { width }), () => this.w.t("announceWidth", { title: p.title, size: widthWord(this.w, width) })),
        height: (height: Height) => this.change(at, p.id, (now) => resizePanel(now, p.id, { height }), () => this.w.t("announceHeight", { title: p.title, size: heightWord(this.w, height) })),
        step: (step) => this.change(at, p.id, (now) => movePanel(now, p.id, step), (next) => this.w.t("announceMoved", { title: p.title, place: placeOf(placed(next), p.id) }), true),
        transfer: (to) => void this.transfer(at, p, to),
        remove: () => this.askRemove(at, p),
        turnOff: this.local.known(p.id).state?.approved ? () => void this.local.revoke(p.id).then((why) => why !== null && tell(this.w, automationToast(p.id), this.w.t("actFailed", { reason: why }))) : null,
        automate: frame?.automate,
        close: () => this.closeOverlay(),
      }, this.data.dashboards.filter((o) => o.id !== at).map((o) => ({ id: o.id, name: o.name, icon: o.icon, full: o.panels.length >= this.data.limits.maxPanels })), frame?.from),
    );
  }

  /**
   * Moves panel `p` from dashboard `at` to dashboard `to` in one write (the backend places it on
   * the first empty slot it fits there); nothing is sent when `at` is no longer shown or the panel
   * left it since the menu opened. The page stays on `at`: the person moves on with their work.
   */
  private async transfer(at: string, p: PanelData, to: string): Promise<void> {
    this.closeOverlay();
    const d = this.current();
    if (d?.id !== at || !d.panels.some((q) => q.id === p.id)) return;
    // Said by its toast once saved (with the way to the dashboard it went to); a failure by its own.
    if (!(await this.write(this.data.transfer(p.id, to))).ok) return;
    const name = this.data.dashboards.find((o) => o.id === to)?.name ?? "";
    toast(this.w.t("announceTransferred", { title: p.title, name }), { action: { label: this.w.t("openDashboard"), run: () => this.go(to) } });
  }

  /**
   * Applies a menu's change to the dashboard `at` as it is when the person acts, not as it was when
   * the menu opened (the file may have changed since): nothing is saved when the dashboard or the
   * panel is gone.
   */
  private change(at: string, panelId: string, next: (panels: Placed<PanelData>[]) => readonly Placed<PanelData>[], said?: (next: readonly Placed<PanelData>[]) => string, keep = false): void {
    const d = this.current();
    if (d?.id !== at || !d.panels.some((p) => p.id === panelId)) {
      this.closeOverlay();
      return;
    }
    const panels = this.fits(() => next(this.placedPanels(d)));
    if (!panels) return;
    if (keep) this.keep = panelId;
    void this.commit(d, panels, said && (() => said(panels)));
  }

  /** The layout `next` answers, or `null` and a toast saying it has no room (`NoRoom`): nothing is sent. */
  private fits<T>(next: () => T): T | null {
    try {
      return next();
    } catch (e) {
      if (!(e instanceof NoRoom)) throw e;
      this.closeOverlay();
      tellSave(this.w.t("saveFailed", { reason: this.w.t("noRoom") }));
      return null;
    }
  }

  private askRemove(at: string, p: PanelData): void {
    const asks = removeAsks(p);
    const go = () => this.change(at, p.id, (now) => removePanel(now, p.id), () => this.w.t("announceRemoved", { title: p.title }));
    if (asks === null) {
      this.closeOverlay();
      go();
      return;
    }
    const body = "items" in asks ? this.w.plural("removeTodos", asks.items) : this.w.t("automated" in asks ? "removeAutomated" : "removeNote");
    this.showOverlay(confirmDialog(this.w, this.w.t("removeTitle", { title: p.title }), body, this.w.t("remove"), go, () => this.closeOverlay()));
  }

  private openChooser(slot: EmptySlot, anchor: string): void {
    send(...this.chooser.open(slot, anchor));
  }

  /** Ctrl K › Add a panel, the bar's menu or an empty dashboard's button: the chooser on the last slot, the whole row after the panels. */
  addPanelCommand(): void {
    const d = this.current();
    const slots = d && this.data.writable ? emptySlots(this.placedPanels(d), this.narrow) : [];
    const slot = slots.at(-1);
    const button = slot && (this.grid?.buttons.get(slotKey(slot)) ?? this.emptyAdd);
    if (slot && button) this.openChooser(slot, button.id);
  }

  /** The details dialog of the dashboard shown, opening on `left` (a draft left open); what is typed in it is kept until it closes. */
  openDetails(left?: { name: string; icon: string }): void {
    const d = this.current();
    if (!d || !this.data.writable) return;
    // Saved over the dashboard as it is then, not as it was when the dialog opened; a refusal is the dialog's to show.
    const save = async (name: string, icon: string) => {
      const now = this.current();
      if (now?.id !== d.id) return this.w.t("noSuchText");
      const r = await this.write(this.data.saveDashboard({ ...now, name, icon }), null);
      return r.ok ? null : refusal(this.w, r, "detailsFailed");
    };
    const keep = (name: string, icon: string): void => drafts().details.set({ dashboard: d.id, name, icon });
    const node = detailsDialog(this.w, d, save, () => this.closeOverlay(), () => this.overlay?.node === node, left ?? d, keep);
    this.showOverlay(node);
    if (this.overlay) this.overlay.details = true;
  }

  private openDelete(): void {
    const d = this.current();
    if (!d || this.data.dashboards.length < 2) return;
    const body = deleteWords(this.w, deleteCounts(d));
    this.showOverlay(
      confirmDialog(this.w, this.w.t("deleteTitle", { name: d.name }), body, this.w.t("delete"), () => void this.deleteDashboard(d.id), () => this.closeOverlay()),
    );
  }

  // ---- Changes ----

  private go(id: string | null): void {
    navigate({ path: id === null ? [] : [id] });
  }

  async create(): Promise<void> {
    if (!this.data.writable) return;
    if (this.data.dashboards.length >= this.data.limits.maxDashboards) {
      toast(this.w.t("atLimit", { count: this.data.limits.maxDashboards }), { tone: "warning" });
      return;
    }
    const r = await this.write(this.data.createDashboard());
    if (r.ok) this.go(r.value.id);
  }

  private async deleteDashboard(id: string): Promise<void> {
    const r = await this.write(this.data.deleteDashboard(id));
    if (r.ok && this.path[0] === id) this.go(null);
  }

  /** Moves dashboard `id` to index `to`; `byKey`: by Alt+←/→, said once saved (the strip's own moves are the shell's). */
  private async reorder(id: string, to: number, byKey = false): Promise<void> {
    const ids = reordered(this.data.dashboards.map((d) => d.id), id, to);
    if (!ids) return;
    // The first dashboard is shown without a path: name it, so moving it keeps it shown.
    const shown = this.current()?.id;
    if (this.path.length === 0 && shown !== undefined) {
      this.path = [shown];
      navigate({ path: [shown], replace: true });
    }
    const r = await this.write(this.data.order(ids));
    const name = this.data.dashboards.find((d) => d.id === id)?.name ?? "";
    if (byKey && r.ok) announce(this.w.t("announceDashboardMoved", { name, place: to + 1 }));
  }

  private async add(at: string, slot: EmptySlot, c: Choice): Promise<void> {
    this.closeOverlay();
    const d = this.current();
    if (d?.id !== at) return;
    const config = startingConfig(c);
    const panel: PanelData = { id: newId("p"), plugin: c.plugin, panel: c.panel, title: c.title, width: c.width, height: c.height, column: slot.column, row: slot.row, config };
    const panels = this.fits(() => placePanel(this.placedPanels(d), panel, { row: slot.row, column: slot.column, columns: this.narrow ? null : slot.columns }));
    if (!panels) return;
    if (c.plugin === OWN && c.panel === NOTE) this.open = panel.id;
    await this.commit(d, panels);
  }

  /**
   * The shell's grid dropped a panel: placed with the ported functions and saved, unless the drop
   * is not one, names no panel here or changes nothing; one with no room is told in a toast.
   */
  private dropped<T extends { key: string }>(payload: unknown, read: (p: unknown) => T | null, place: (panels: Placed<PanelData>[], drop: T) => Placed<PanelData>[] | null): void {
    const d = this.current();
    const drop = read(payload);
    if (!d || !drop || !this.data.writable || this.narrow) return;
    const next = this.fits(() => place(this.placedPanels(d), drop));
    if (!next) return;
    this.keep = drop.key;
    void this.commit(d, next);
  }

  /**
   * Saves `d` with `panels` placed; draws the result. `said`: what a menu change says once saved,
   * in the view's live region (a drop is said by the shell's grid); a failure is its toast, read out.
   */
  private async commit(d: DashboardData, panels: readonly Placed<PanelData>[], said?: () => string): Promise<Outcome> {
    this.closeOverlay();
    const r = await this.write(this.data.saveDashboard({ ...d, panels: panels.map((p) => ({ ...p })) }));
    if (said && r.ok) announce(said());
    return r;
  }

  private async savePanel(id: string, change: { config: Record<string, unknown>; title?: string }, what: Key | null = "saveFailed"): ReturnType<GridHost["savePanel"]> {
    const refused = (why: string) => {
      if (what !== null) tellSave(why);
      return { ok: false as const, why };
    };
    const d = this.current();
    if (!d) return refused(this.w.t("noSuchText"));
    const max = this.data.limits.maxConfigKB;
    if (configBytes(change.config) > max * 1024) return refused(this.w.t("configTooLarge", { size: this.w.bytes(configBytes(change.config)), max: this.w.bytes(max * 1024) }));
    const panels = d.panels.map((p) => (p.id === id ? { ...p, config: change.config, ...(change.title ? { title: change.title } : {}) } : p));
    const r = await this.write(this.data.saveDashboard({ ...d, panels }), what);
    return r.ok ? { ok: true, hash: asHashes(r.value.hashes)[id] } : { ok: false, why: r.conflict ? this.w.t("conflict") : r.reason };
  }

  /**
   * One write to the file, under way: its start is told when it runs on, its refusal in a toast
   * (`what`: the words around the backend's; `null`: its caller answers who asked instead), and the
   * file as read after it is drawn.
   */
  private async write<T extends object>(sent: Promise<Outcome<T>>, what: Key | null = "saveFailed"): Promise<Outcome<T>> {
    const slow = slowSave(this.w);
    const r = await sent;
    slow.end(r.ok ? null : refusal(this.w, r, what ?? "saveFailed"), what !== null);
    this.render();
    return r;
  }
}
