// The page's header (wiki: Dashboard plugin › Dashboards): a `ui-page-header` titled Dashboard,
// the shown dashboard's count of panels under it, and its toolbar: the dashboards as tabs (icon
// and name, the current one marked) as its control, and one ⋯ menu, "Actions for {name}", the same
// at every width: add a panel, rename or change icon, move left or right, new dashboard, delete.
// Reordered too by dragging a name or Ctrl+Shift+←/→ on a focused name (the shell's tab strip), and
// Alt+←/→, which moves the focused one; a move by the menu or Alt is said in the live region. Below
// 48 rem the shell draws the tabs as a picker (`collapse`): a chip that opens the list. The strip's
// own "+" is not used: the shell draws it only on `look: "browser"`, and not in the picker.

import { LiveProp, el, insert, remove, setProp, type ElementNode, type MutationRecord, type ToolbarItem } from "@papote/plugin/view";
import type { DashboardData } from "../shared/types.ts";
import type { Words } from "./strings.ts";

export interface BarHost {
  readonly w: Words;
  select(id: string): void;
  create(): void;
  /** Moves dashboard `id` to index `to`; `byKey`: by Alt+←/→, which the page says. */
  move(id: string, to: number, byKey?: boolean): void;
  openDetails(): void;
  openDelete(): void;
  addPanel(): void;
}

export interface BarView {
  dashboards: readonly DashboardData[];
  current: string;
  writable: boolean;
  atLimit: boolean;
  /** The shown dashboard's panels, said under the title; null: none shown. */
  panels: number | null;
}

export class Bar {
  readonly node: ElementNode<"ui-page-header">;
  private readonly meta: LiveProp<"ui-page-header", "meta">;
  private shown: BarView | null = null;
  private tabs: ElementNode<"ui-tab">[] = [];
  /** The toolbar drawn, and its menu's entries as text: set again when they change (the current dashboard moved). */
  private bar: { node: ElementNode<"ui-page-toolbar">; items: string } | null = null;

  private readonly host: BarHost;

  constructor(host: BarHost) {
    this.host = host;
    this.node = el("ui-page-header", { title: host.w.t("title"), icon: "layout-dashboard" });
    this.meta = new LiveProp(this.node, "meta");
  }

  render(view: BarView): MutationRecord[] {
    const before = this.shown;
    this.shown = view;
    const nameOf = (v: BarView) => v.dashboards.find((d) => d.id === v.current)?.name;
    const sameShape =
      before !== null &&
      before.writable === view.writable &&
      before.atLimit === view.atLimit &&
      before.dashboards.length === view.dashboards.length &&
      before.current === view.current &&
      nameOf(before) === nameOf(view);
    const meta = this.meta.set(view.panels === null ? null : this.host.w.plural("panelsCount", view.panels));
    if (sameShape) return [...this.retab(view), ...meta];
    const out: MutationRecord[] = [];
    if (before !== null) out.push(remove(this.node, 0));
    out.push(insert(this.node, 0, this.toolbar(view)), ...meta);
    return out;
  }

  /** Same count of tabs: each tab's props follow the dashboard now at its place (focus stays put). */
  private retab(view: BarView): MutationRecord[] {
    const out: MutationRecord[] = [];
    view.dashboards.forEach((d, i) => {
      const tab = this.tabs[i];
      if (!tab) return;
      const next = { key: d.id, label: d.name, icon: d.icon, current: d.id === view.current };
      for (const k of ["key", "label", "icon", "current"] as const) {
        if (tab.props[k] !== next[k]) {
          out.push(setProp(tab, k, next[k]));
          tab.props[k] = next[k];
        }
      }
    });
    const items = this.items(view);
    if (this.bar && JSON.stringify(items) !== this.bar.items) {
      this.bar.items = JSON.stringify(items);
      out.push(setProp(this.bar.node, "items", items));
    }
    return out;
  }

  /**
   * The ⋯ menu's entries, all of them there at every width (none folds in or out of the bar): the
   * shown dashboard's, then New dashboard, then Delete. Move left and Move right do what dragging a
   * tab and Alt+←/→ do.
   */
  private items(view: BarView): ToolbarItem[] {
    const { w } = this.host;
    const off = !view.writable;
    const at = view.dashboards.findIndex((d) => d.id === view.current);
    return [
      { key: "add-panel", label: w.t("addPanel"), icon: "plus", show: "menu", disabled: off },
      { key: "details", label: w.t("details"), icon: "pencil", show: "menu", disabled: off },
      { key: "left", label: w.t("moveLeft"), icon: "arrow-left", show: "menu", disabled: off || at <= 0 },
      { key: "right", label: w.t("moveRight"), icon: "arrow-right", show: "menu", disabled: off || at < 0 || at >= view.dashboards.length - 1 },
      { key: "new", label: w.t("newDashboard"), icon: "plus", show: "menu", separator: true, disabled: off || view.atLimit },
      { key: "delete", label: w.t("deleteDashboard"), icon: "trash-2", show: "menu", danger: true, separator: true, disabled: off || view.dashboards.length < 2 },
    ];
  }

  /** The tabs as the toolbar's control; the shown dashboard's menu, and New dashboard, in its ⋯. */
  private toolbar(view: BarView): ElementNode<"ui-page-toolbar"> {
    const { w } = this.host;
    this.tabs = view.dashboards.map((d) => el("ui-tab", { key: d.id, label: d.name, icon: d.icon, current: d.id === view.current }));
    const strip = el("ui-tabs", { label: w.t("barLabel"), reorderable: view.writable, collapse: true, keys: ["Alt+ArrowLeft", "Alt+ArrowRight"] }, this.tabs, {
      select: (p) => this.host.select(p.key),
      reorder: (p) => this.host.move(p.key, p.to),
      // The focused tab (`key`), else the current one (a shell that does not say which).
      key: (k) => {
        const s = this.shown;
        if (!s?.writable) return;
        const id = typeof k.key === "string" && s.dashboards.some((d) => d.id === k.key) ? k.key : s.current;
        this.step(id, k.name === "Alt+ArrowLeft" ? -1 : 1);
      },
    });
    const name = view.dashboards.find((d) => d.id === view.current)?.name ?? "";
    const items = this.items(view);
    const node = el("ui-page-toolbar", { label: w.t("barActions"), overflowLabel: w.t("dashboardMenu", { name }), items }, [strip], {
      press: ({ key }) => {
        if (key === "new") this.host.create();
        else if (key === "details") this.host.openDetails();
        else if (key === "add-panel") this.host.addPanel();
        else if (key === "delete") this.host.openDelete();
        else if (key === "left" || key === "right") this.step(this.shown?.current ?? "", key === "left" ? -1 : 1);
      },
    });
    this.bar = { node, items: JSON.stringify(items) };
    return node;
  }

  /** Moves dashboard `id` one place left (`-1`) or right, said once saved. */
  private step(id: string, by: -1 | 1): void {
    const i = this.shown?.dashboards.findIndex((d) => d.id === id) ?? -1;
    if (i >= 0) this.host.move(id, i + by, true);
  }
}
