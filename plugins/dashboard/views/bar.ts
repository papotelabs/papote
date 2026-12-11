// The page's header (wiki: Dashboard plugin › Dashboards): a `ui-page-header` titled Dashboard,
// the shown dashboard's count of panels under it, and its toolbar: the dashboards as tabs (icon
// and name, the current one marked) as its control, **New dashboard** as its action, and in its ⋯
// menu what the pencil's menu held (rename or change icon, add a panel, delete). Reordered by
// dragging a name or Ctrl+Shift+←/→ on a focused name (the shell's tab strip), and Alt+←/→, which
// moves the focused one and is said in the live region. Below 48 rem the shell draws the tabs as
// a picker (`collapse`): a chip that opens the list.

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
    return out;
  }

  /** The tabs as the toolbar's control; New dashboard as its action; the dashboard's menu in its ⋯. */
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
        const i = s.dashboards.findIndex((d) => d.id === id);
        this.host.move(id, i + (k.name === "Alt+ArrowLeft" ? -1 : 1), true);
      },
    });
    const name = view.dashboards.find((d) => d.id === view.current)?.name ?? "";
    const off = !view.writable;
    const items: ToolbarItem[] = [
      { key: "new", label: w.t("newDashboard"), icon: "plus", show: "auto", disabled: off || view.atLimit },
      { key: "details", label: w.t("details"), icon: "pencil", show: "menu", disabled: off },
      { key: "add-panel", label: w.t("addPanel"), icon: "plus", show: "menu", disabled: off },
      { key: "delete", label: w.t("deleteDashboard"), icon: "trash-2", show: "menu", danger: true, separator: true, disabled: off || view.dashboards.length < 2 },
    ];
    return el("ui-page-toolbar", { label: w.t("barActions"), overflowLabel: w.t("dashboardMenu", { name }), items }, [strip], {
      press: ({ key }) => {
        if (key === "new") this.host.create();
        else if (key === "details") this.host.openDetails();
        else if (key === "add-panel") this.host.addPanel();
        else if (key === "delete") this.host.openDelete();
      },
    });
  }
}
