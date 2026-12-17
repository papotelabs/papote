// The Dashboard tab's page (wiki: Dashboard plugin): the header (bar.ts), then the messages, the
// grid of the shown dashboard and the overlays (one at a time). It holds what is shown, turns the person's actions
// into layout changes with the ported placing functions, sends them with the version read, and
// draws again after each answer and each `changed` event from the backend.

import { ROOT_ID, announce, el, insert, navigate, remove, send, toast, workspaceLink, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { NoRoom, emptySlots, movePanel, placeOf, placePanel, placed, removePanel, resizePanel, type EmptySlot, type Height, type Placed } from "../shared/layout.ts";
import { NOTE, OWN, asHashes, configBytes, type DashboardData, type PanelData } from "../shared/types.ts";
import { Bar } from "./bar.ts";
import { chooser } from "./chooser.ts";
import { Data, type Outcome } from "./data.ts";
import { confirmDialog, detailsDialog, panelMenu } from "./dialogs.ts";
import { moved, readMove, readResize, resized } from "./drop.ts";
import { Grid, slotKey, type GridHost } from "./grid.ts";
import { Local } from "./local.ts";
import { deleteCounts, heightWord, newId, panelState, removeAsks, removeOnly, reordered, startingConfig, widthWord, type Choice } from "./model.ts";
import { words, type Words } from "./strings.ts";

/** What an open chooser was built from: rebuilt only when it changes. */
interface ChooserState {
  slot: EmptySlot;
  anchor: string;
  inputs: string;
  list: Data["list"];
}

export class Page {
  w: Words;
  readonly data = new Data();
  readonly local = new Local();
  private narrow: boolean;
  private path: string[] = [];
  private root: ElementNode<"ui-stack"> | null = null;
  private banner!: ElementNode<"ui-stack">;
  private main!: ElementNode<"ui-stack">;
  private overlays!: ElementNode<"ui-stack">;
  private bar!: Bar;
  private grid: Grid | null = null;
  private gridOf = "";
  /** The one overlay shown; `chooser` is set when it is the chooser, with what it was built from. */
  private overlay: { node: ElementNode; chooser: ChooserState | null } | null = null;
  private mainKey = "";
  private mainCount = 0;
  private bannerCount = 0;
  private firstRunShown = false;
  /** A Note just added: it opens on its text. */
  private open: string | null = null;
  /** The panel just moved, kept in the tree by the next draw (the keyboard's focus, a lent worker). */
  private keep: string | null = null;
  private message: { text: string; tone: "warning" | "danger" } | null = null;

  constructor(locale: string, size: string) {
    this.w = words(locale);
    this.narrow = size === "compact";
  }

  /** Builds the page anew (first draw, or another locale). */
  mount(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.banner = el("ui-stack", { gap: 2 });
    this.main = el("ui-stack", { gap: 2 });
    this.overlays = el("ui-stack", {});
    this.overlay = null;
    this.message = null;
    this.grid?.dispose();
    this.grid = null;
    this.gridOf = "";
    this.mainKey = "";
    this.mainCount = 0;
    this.bannerCount = 0;
    this.firstRunShown = false;
    this.bar = new Bar({
      w: this.w,
      select: (id) => this.go(id),
      create: () => void this.create(),
      move: (id, to, byKey) => void this.reorder(id, to, byKey),
      openDetails: () => this.openDetails(),
      openDelete: () => this.openDelete(),
      addPanel: () => this.addPanelCommand(),
    });
    // The header pads itself; the messages, the grid and the overlays sit in the padded body under it.
    this.root = el("ui-stack", { gap: 0 }, [this.bar.node, el("ui-stack", { gap: 3, pad: 3 }, [this.banner, this.main, this.overlays])]);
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

  /** Reads the file and the lent panels, then draws. */
  async load(): Promise<void> {
    await Promise.all([this.data.read(), this.data.readList()]);
    this.render();
  }

  async reload(): Promise<void> {
    await this.data.read();
    this.render();
  }

  async relist(): Promise<void> {
    await this.data.readList();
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
    const out: MutationRecord[] = [...this.drawBanner()];
    const a = this.data.answer;
    const d = this.current();
    out.push(
      ...this.bar.render({
        dashboards: this.data.dashboards,
        current: d?.id ?? "",
        writable: this.data.writable,
        atLimit: this.data.dashboards.length >= this.data.limits.maxDashboards,
        panels: d === null ? null : d.panels.length,
      }),
    );
    if (a === null) return [...out, ...this.setMain("wait", () => [el("ui-spinner", { label: this.w.t("loading") })])];
    if (d === null && a.state !== "unreadable") {
      return [
        ...out,
        ...this.setMain("none", () => [
          el("ui-empty", { title: this.w.t("noSuchTitle"), text: this.w.t("noSuchText"), icon: "circle-help" }, [el("ui-button", { tone: "primary" }, [this.w.t("openFirst")], { press: () => this.go(null) })]),
        ]),
      ];
    }
    if (d === null) return [...out, ...this.setMain("read-only", () => [el("ui-text", { emphasis: "low" }, [this.w.t("readOnly")])])];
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
    const panels = this.placedPanels(d);
    const states = new Map(panels.map((p) => [p.id, panelState(p, this.data.list)]));
    const slots = this.data.writable ? emptySlots(panels, this.narrow) : [];
    out.push(...this.grid.render({ name: d.name, panels, states, slots, open: this.open, editable: this.data.writable && !this.narrow, keep: this.keep }));
    this.open = null;
    this.keep = null;
    out.push(...this.firstRun(panels.length === 0 && this.data.writable), ...this.refreshChooser());
    return out;
  }

  /** Replaces the main area's content when `key` changes. */
  private setMain(key: string, build: () => ElementNode[], force = false): MutationRecord[] {
    if (this.mainKey === key && !force) return [];
    const out: MutationRecord[] = [];
    for (let i = this.mainCount - 1; i >= 0; i -= 1) out.push(remove(this.main, i));
    this.mainKey = key;
    this.firstRunShown = false;
    this.grid?.dispose();
    this.grid = null;
    this.gridOf = "";
    const nodes = build();
    nodes.forEach((n, i) => out.push(insert(this.main, i, n)));
    this.mainCount = nodes.length;
    return out;
  }

  /** The line under an empty dashboard that says what a panel is. */
  private firstRun(show: boolean): MutationRecord[] {
    if (show === this.firstRunShown) return [];
    this.firstRunShown = show;
    this.mainCount += show ? 1 : -1;
    return show ? [insert(this.main, 1, el("ui-text", { emphasis: "low" }, [this.w.t("firstRun")]))] : [remove(this.main, 1)];
  }

  private drawBanner(): MutationRecord[] {
    const out: MutationRecord[] = [];
    for (let i = this.bannerCount - 1; i >= 0; i -= 1) out.push(remove(this.banner, i));
    const lines: ElementNode[] = [];
    const a = this.data.answer;
    if (this.data.readError !== null) lines.push(el("ui-text", { tone: "danger" }, [this.w.t("readFailed", { reason: this.data.readError })]));
    if (a?.state === "unreadable") lines.push(el("ui-text", { tone: "danger" }, [this.w.t("unreadable", { reason: a.reason ?? "" })]));
    if (this.data.readError !== null || a?.state === "unreadable") {
      const again = el("ui-button", {}, [this.w.t("tryAgain")], { press: () => void this.reload() });
      const folder = el("ui-link", { href: workspaceLink(["files", ".papote", "dashboard"]) }, [this.w.t("openFolder")]);
      lines.push(el("ui-row", { gap: 3, align: "center" }, [again, folder]));
    }
    if (this.message) {
      const m = this.message;
      lines.push(el("ui-row", { gap: 2, align: "center", justify: "between" }, [el("ui-text", { tone: m.tone }, [m.text]), el("ui-icon-button", { icon: "x", label: this.w.t("cancel"), size: "small" }, [], { press: () => { this.message = null; this.render(); } })]));
    }
    lines.forEach((n, i) => out.push(insert(this.banner, i, n)));
    this.bannerCount = lines.length;
    return out;
  }

  private hostBase() {
    return {
      w: this.w,
      data: this.data,
      local: this.local,
      reload: () => void this.reload(),
      dashboardId: () => this.current()?.id ?? "",
      openMenu: (p: PanelData, where: { anchor: string } | { at: { x: number; y: number } }) => this.openMenu(p, where),
      savePanel: (id: string, change: { config: Record<string, unknown>; title?: string }) => this.savePanel(id, change),
      todo: (op: "add" | "set" | "remove" | "clear-done", args: Record<string, unknown>) => this.todo(op, args),
    };
  }

  // ---- Overlays ----

  /** The records that put `node` in the overlay place, in front of any other overlay. */
  private swapOverlay(node: ElementNode, chooser: ChooserState | null = null): MutationRecord[] {
    const out: MutationRecord[] = [];
    if (this.overlay) out.push(remove(this.overlays, 0));
    this.overlay = { node, chooser };
    out.push(insert(this.overlays, 0, node));
    return out;
  }

  private showOverlay(node: ElementNode): void {
    send(...this.swapOverlay(node));
  }

  private closeOverlay(): void {
    if (!this.overlay) return;
    this.overlay = null;
    send(remove(this.overlays, 0));
  }

  private openMenu(p: PanelData, where: { anchor: string } | { at: { x: number; y: number } }): void {
    const d = this.current();
    if (!d || !this.data.writable) return;
    const panels = this.placedPanels(d);
    const state = panelState(p, this.data.list);
    const at = d.id;
    this.showOverlay(
      panelMenu(this.w, p, where, { at: placeOf(panels, p.id), count: panels.length }, removeOnly(state), {
        width: (width) => this.change(at, p.id, (now) => resizePanel(now, p.id, { width }), () => this.w.t("announceWidth", { title: p.title, size: widthWord(this.w, width) })),
        height: (height: Height) => this.change(at, p.id, (now) => resizePanel(now, p.id, { height }), () => this.w.t("announceHeight", { title: p.title, size: heightWord(this.w, height) })),
        step: (step) => this.change(at, p.id, (now) => movePanel(now, p.id, step), (next) => this.w.t("announceMoved", { title: p.title, place: placeOf(placed(next), p.id) }), true),
        transfer: (to) => void this.transfer(at, p, to),
        remove: () => this.askRemove(at, p),
        turnOff: this.local.known(p.id).state?.approved ? () => void this.local.revoke(p.id).then((why) => why !== null && toast(this.w.t("actFailed", { reason: why }), { tone: "danger" })) : null,
        close: () => this.closeOverlay(),
      }, this.data.dashboards.filter((o) => o.id !== at).map((o) => ({ id: o.id, name: o.name, icon: o.icon, full: o.panels.length >= this.data.limits.maxPanels }))),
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
    const r = await this.data.transfer(p.id, to);
    this.settle(r);
    const name = this.data.dashboards.find((o) => o.id === to)?.name ?? "";
    // Said by its toast once saved (with the way to the dashboard it went to); a failure by the page.
    if (!r.ok) this.say(r, () => "");
    else toast(this.w.t("announceTransferred", { title: p.title, name }), { action: { label: this.w.t("openDashboard"), run: () => this.go(to) } });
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

  /** The layout `next` answers, or `null` and the page's error when it has no room (`NoRoom`): nothing is sent. */
  private fits<T>(next: () => T): T | null {
    try {
      return next();
    } catch (e) {
      if (!(e instanceof NoRoom)) throw e;
      this.closeOverlay();
      this.message = { text: this.w.t("saveFailed", { reason: this.w.t("noRoom") }), tone: "danger" };
      this.render();
      announce(this.message.text, { assertive: true });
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
    send(...this.buildChooser(slot, anchor));
  }

  /** Builds the chooser again only when what it shows changed (so a `changed` event keeps its focus). */
  private refreshChooser(): MutationRecord[] {
    const c = this.overlay?.chooser;
    if (!c) return [];
    const d = this.current();
    if (!d) return [];
    const { inputs } = this.chooserInputs(d);
    if (inputs === c.inputs && this.data.list === c.list) return [];
    return this.buildChooser(c.slot, c.anchor);
  }

  private chooserInputs(d: DashboardData): { inputs: string; full: number | null } {
    const full = d.panels.length >= this.data.limits.maxPanels ? this.data.limits.maxPanels : null;
    return { inputs: `${d.id}|${this.narrow}|${full}`, full };
  }

  private buildChooser(slot: EmptySlot, anchor: string): MutationRecord[] {
    const d = this.current();
    if (!d) return [];
    const { inputs, full } = this.chooserInputs(d);
    const list = this.data.list;
    const node = chooser(this.w, { slot, anchor, narrow: this.narrow, list, full }, (c) => this.add(d.id, slot, c), () => this.closeOverlay());
    return this.swapOverlay(node, { slot, anchor, inputs, list });
  }

  /** Ctrl K › Add a panel, or the bar's menu: the chooser on the last empty slot. */
  addPanelCommand(): void {
    const d = this.current();
    const slots = d && this.data.writable ? emptySlots(this.placedPanels(d), this.narrow) : [];
    const slot = slots.at(-1);
    const button = slot && this.grid?.buttons.get(slotKey(slot));
    if (slot && button) this.openChooser(slot, button.id);
  }

  openDetails(): void {
    const d = this.current();
    if (!d || !this.data.writable) return;
    this.showOverlay(
      detailsDialog(
        this.w,
        d,
        async (name, icon) => {
          // The dashboard as it is when saved, not as it was when the dialog opened.
          const now = this.current();
          if (now?.id !== d.id) return this.w.t("noSuchText");
          return this.why(await this.data.saveDashboard({ ...now, name, icon }));
        },
        () => this.closeOverlay(),
      ),
    );
  }

  private openDelete(): void {
    const d = this.current();
    if (!d || this.data.dashboards.length < 2) return;
    const n = deleteCounts(d);
    const body = n.panels === 0 ? this.w.t("deleteEmpty") : this.w.t("deleteBody", { panels: this.w.plural("panelsCount", n.panels), todos: this.w.plural("todosCount", n.todos) });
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
    const r = await this.data.createDashboard();
    this.settle(r);
    if (r.ok) this.go(r.value.id);
  }

  private async deleteDashboard(id: string): Promise<void> {
    const r = await this.data.deleteDashboard(id);
    this.settle(r);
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
    const r = await this.data.order(ids);
    this.settle(r);
    const name = this.data.dashboards.find((d) => d.id === id)?.name ?? "";
    if (byKey) this.say(r, () => this.w.t("announceDashboardMoved", { name, place: to + 1 }));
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
   * is not one, names no panel here or changes nothing; one with no room says the page's error.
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
   * in the view's live region (a drop is said by the shell's grid); a failure is said at once.
   */
  private async commit(d: DashboardData, panels: readonly Placed<PanelData>[], said?: () => string): Promise<Outcome> {
    this.closeOverlay();
    const r = await this.data.saveDashboard({ ...d, panels: panels.map((p) => ({ ...p })) });
    this.settle(r);
    if (said) this.say(r, said);
    return r;
  }

  /** Says how a change made from a menu or a key ended: its result, or why it was not saved. */
  private say(r: Outcome, said: () => string): void {
    if (r.ok) announce(said());
    else if (this.message) announce(this.message.text, { assertive: true });
  }

  private async savePanel(id: string, change: { config: Record<string, unknown>; title?: string }): ReturnType<GridHost["savePanel"]> {
    const d = this.current();
    if (!d) return { ok: false, why: this.w.t("noSuchText") };
    const max = this.data.limits.maxConfigKB;
    if (configBytes(change.config) > max * 1024) return { ok: false, why: this.w.t("configTooLarge", { size: this.w.bytes(configBytes(change.config)), max: this.w.bytes(max * 1024) }) };
    const panels = d.panels.map((p) => (p.id === id ? { ...p, config: change.config, ...(change.title ? { title: change.title } : {}) } : p));
    const r = await this.data.saveDashboard({ ...d, panels });
    this.settle(r);
    return r.ok ? { ok: true, hash: asHashes(r.value.hashes)[id] } : { ok: false, why: this.why(r) ?? "" };
  }

  private async todo(op: "add" | "set" | "remove" | "clear-done", args: Record<string, unknown>): Promise<string | null> {
    const r = await this.data.todo(op, args);
    this.render();
    return this.why(r);
  }

  private why(r: Outcome): string | null {
    return r.ok ? null : r.conflict ? this.w.t("conflict") : r.reason;
  }

  /** Shows how a change ended and draws the file as now read. */
  private settle(r: Outcome): void {
    if (r.ok) this.message = null;
    else if (r.conflict) this.message = { text: this.w.t("conflict"), tone: "warning" };
    else this.message = { text: this.w.t("saveFailed", { reason: r.reason }), tone: "danger" };
    this.render();
  }
}
