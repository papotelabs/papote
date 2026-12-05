// The bar above the page (wiki: Dashboard plugin › Dashboards): the dashboards as tabs (icon and
// name, the current one marked), **New dashboard**, and the pencil's menu (rename or change icon,
// delete, add a panel). Reordered by dragging a name or Ctrl+Shift+←/→ on a focused name (the
// shell's tab strip), and Alt+←/→, which moves the focused one and is said in the live region.
// Below 48 rem the tabs become a picker: a chip that opens the list.

import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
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
  narrow: boolean;
  writable: boolean;
  atLimit: boolean;
}

export class Bar {
  readonly node: ElementNode<"ui-row">;
  private shown: BarView | null = null;
  private tabs: ElementNode<"ui-tab">[] = [];

  private readonly host: BarHost;

  constructor(host: BarHost) {
    this.host = host;
    this.node = el("ui-row", { gap: 2, align: "center", justify: "between", wrap: true });
  }

  render(view: BarView): MutationRecord[] {
    const before = this.shown;
    this.shown = view;
    const nameOf = (v: BarView) => v.dashboards.find((d) => d.id === v.current)?.name;
    const sameShape =
      before !== null &&
      before.narrow === view.narrow &&
      before.writable === view.writable &&
      before.atLimit === view.atLimit &&
      before.dashboards.length === view.dashboards.length &&
      before.current === view.current &&
      nameOf(before) === nameOf(view);
    if (sameShape && !view.narrow) return this.retab(view);
    const out: MutationRecord[] = [];
    if (before !== null) out.push(remove(this.node, 1), remove(this.node, 0));
    out.push(insert(this.node, 0, this.left(view)), insert(this.node, 1, this.right(view)));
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

  private left(view: BarView): ElementNode {
    const { w } = this.host;
    const add = el("ui-button", { icon: "plus", emphasis: "low", size: "small", disabled: !view.writable || view.atLimit, label: w.t("newDashboard") }, [w.t("newDashboard")], {
      press: () => this.host.create(),
    });
    if (view.narrow) return el("ui-row", { gap: 2, align: "center" }, [this.picker(view), add]);
    this.tabs = view.dashboards.map((d) => el("ui-tab", { key: d.id, label: d.name, icon: d.icon, current: d.id === view.current }));
    const strip = el("ui-tabs", { label: w.t("barLabel"), reorderable: view.writable, keys: ["Alt+ArrowLeft", "Alt+ArrowRight"] }, this.tabs, {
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
    return el("ui-row", { gap: 2, align: "center" }, [strip, add]);
  }

  private picker(view: BarView): ElementNode {
    const { w } = this.host;
    const current = view.dashboards.find((d) => d.id === view.current);
    const name = current?.name ?? "";
    const chip: ElementNode<"ui-chip"> = el("ui-chip", { caret: true, size: "large", ...(current ? { icon: current.icon } : {}) }, [name], {
      press: () => send(setProp(pop, "open", true)),
    });
    const list = el("ui-listbox", { label: w.t("barLabel"), value: view.current, options: view.dashboards.map((d) => ({ value: d.id, label: d.name, icon: d.icon })) }, [], {
      change: (p) => {
        send(setProp(pop, "open", false));
        this.host.select(p.value);
      },
    });
    const pop: ElementNode<"ui-popover"> = el("ui-popover", { open: false, anchor: chip.id, label: w.t("switchDashboard", { name }) }, [list], {
      close: () => send(setProp(pop, "open", false)),
    });
    return el("ui-row", { gap: 1 }, [chip, pop]);
  }

  private right(view: BarView): ElementNode {
    const { w } = this.host;
    const current = view.dashboards.find((d) => d.id === view.current);
    const pencil: ElementNode<"ui-icon-button"> = el("ui-icon-button", { icon: "pencil", label: w.t("dashboardMenu", { name: current?.name ?? "" }), disabled: !view.writable }, [], {
      press: () => send(setProp(menu, "open", true)),
    });
    const close = () => send(setProp(menu, "open", false));
    const menu: ElementNode<"ui-menu"> = el("ui-menu", { open: false, anchor: pencil.id, label: w.t("dashboardMenu", { name: current?.name ?? "" }) }, [
      el("ui-menu-item", { label: w.t("details"), icon: "pencil" }, [], { select: () => this.host.openDetails() }),
      el("ui-menu-item", { label: w.t("addPanel"), icon: "plus" }, [], { select: () => this.host.addPanel() }),
      el("ui-divider"),
      el("ui-menu-item", { label: w.t("deleteDashboard"), icon: "trash-2", danger: true, disabled: view.dashboards.length < 2 }, [], { select: () => this.host.openDelete() }),
    ], { close });
    return el("ui-row", { gap: 1 }, [pencil, menu]);
  }
}
