// The page's header (wiki: Dashboard plugin › The header): a `ui-page-header` led by its tabs
// (`lead: "tabs"`): the dashboards as tabs (icon and name, the current one underlined) from its
// start, the strip's own "+" (New dashboard) right after them while the file is writable and under
// the limit of dashboards; then, at the row's end, the shown dashboard's count of panels, Add a
// panel (primary, disabled while read-only or while no dashboard is shown) and one ⋯ menu,
// "Actions for {name}": rename or change icon, move left or right, delete (and New dashboard,
// disabled, while the "+" is not there: read-only or at the limit). The title "Dashboard" is not
// drawn but still names the header. Reordered too by dragging a name or Ctrl+Shift+←/→ on a focused
// name (the shell's tab strip), and Alt+←/→, which moves the focused one; a move by the menu or Alt
// is said in the live region. When narrow the shell hides the count first, then scrolls the tabs
// while "+", Add a panel and ⋯ stay in view, and below 24 rem draws Add a panel as its icon alone
// (`grid-2x2-plus`: a grid with a "+" in a corner, not a second bare "+").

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
  /** The shown dashboard's panels, said before the actions; null: none shown. */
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
    this.node = el("ui-page-header", { title: host.w.t("title"), lead: "tabs" });
    this.meta = new LiveProp(this.node, "meta");
  }

  render(view: BarView): MutationRecord[] {
    const before = this.shown;
    this.shown = view;
    // Another dashboard shown, or renamed, keeps the strip: its tabs and the ⋯'s name change in
    // place, so the strip's scroll and the focused tab stay (a rebuilt strip starts scrolled back).
    const sameShape =
      before !== null &&
      before.writable === view.writable &&
      before.atLimit === view.atLimit &&
      before.dashboards.length === view.dashboards.length;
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
    if (!this.bar) return out;
    const items = this.items(view);
    if (JSON.stringify(items) !== this.bar.items) {
      this.bar.items = JSON.stringify(items);
      out.push(setProp(this.bar.node, "items", items));
    }
    const menu = this.menuLabel(view);
    if (this.bar.node.props.overflowLabel !== menu) {
      out.push(setProp(this.bar.node, "overflowLabel", menu));
      this.bar.node.props.overflowLabel = menu;
    }
    return out;
  }

  /** The ⋯'s name: "Actions for {the shown dashboard}", or the toolbar's own name while none is shown. */
  private menuLabel(view: BarView): string {
    const name = view.dashboards.find((d) => d.id === view.current)?.name;
    return name === undefined ? this.host.w.t("barActions") : this.host.w.t("dashboardMenu", { name });
  }

  /**
   * The toolbar's entries: Add a panel drawn in the bar (primary, its text folded to its icon when
   * narrow; a grid of panels, so it is not mistaken for the strip's "+"), then the ⋯ menu's, the
   * same at every width: the shown dashboard's, then Delete. Each acts on the shown dashboard, so
   * all are disabled while none is (an address naming no dashboard). New dashboard is the strip's
   * "+"; while that is not there (read-only, at the limit) the menu still names it, disabled. Move
   * left and Move right do what dragging a tab and Alt+←/→ do.
   */
  private items(view: BarView): ToolbarItem[] {
    const { w } = this.host;
    const at = view.dashboards.findIndex((d) => d.id === view.current);
    const off = !view.writable || at < 0;
    return [
      { key: "add-panel", label: w.t("addPanel"), icon: "grid-2x2-plus", tone: "primary", disabled: off },
      { key: "details", label: w.t("details"), icon: "pencil", show: "menu", disabled: off },
      { key: "left", label: w.t("moveLeft"), icon: "arrow-left", show: "menu", disabled: off || at === 0 },
      { key: "right", label: w.t("moveRight"), icon: "arrow-right", show: "menu", disabled: off || at >= view.dashboards.length - 1 },
      ...(canCreate(view) ? [] : [{ key: "new", label: w.t("newDashboard"), icon: "plus", show: "menu", separator: true, disabled: true } satisfies ToolbarItem]),
      { key: "delete", label: w.t("deleteDashboard"), icon: "trash-2", show: "menu", danger: true, separator: true, disabled: off || view.dashboards.length < 2 },
    ];
  }

  /** The tabs as the toolbar's control, with the "+" of New dashboard; the shown dashboard's menu in its ⋯. */
  private toolbar(view: BarView): ElementNode<"ui-page-toolbar"> {
    const { w } = this.host;
    this.tabs = view.dashboards.map((d) => el("ui-tab", { key: d.id, label: d.name, icon: d.icon, current: d.id === view.current }));
    const create = canCreate(view);
    const props = { label: w.t("barLabel"), reorderable: view.writable, keys: ["Alt+ArrowLeft", "Alt+ArrowRight"], ...(create ? { addLabel: w.t("newDashboard") } : {}) };
    const strip = el("ui-tabs", props, this.tabs, {
      select: (p) => this.host.select(p.key),
      reorder: (p) => this.host.move(p.key, p.to),
      // The focused tab (`key`), else the current one (a shell that does not say which).
      key: (k) => {
        const s = this.shown;
        if (!s?.writable) return;
        const id = typeof k.key === "string" && s.dashboards.some((d) => d.id === k.key) ? k.key : s.current;
        this.step(id, k.name === "Alt+ArrowLeft" ? -1 : 1);
      },
      // Listened to only while it can be done: the shell draws the "+" for a listener.
      ...(create ? { add: () => this.host.create() } : {}),
    });
    const items = this.items(view);
    const node = el("ui-page-toolbar", { label: w.t("barActions"), overflowLabel: this.menuLabel(view), items }, [strip], {
      press: ({ key }) => {
        if (key === "details") this.host.openDetails();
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

/** Whether a dashboard can be added now: the file writable and under the limit. */
function canCreate(view: BarView): boolean {
  return view.writable && !view.atLimit;
}
