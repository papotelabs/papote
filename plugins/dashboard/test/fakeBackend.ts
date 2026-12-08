// A stand-in for the Dashboard's backend (the handlers of backend/src/plugin.rs), in memory, for the
// tab's tests: the handlers the view calls, with the version check (a counter here; a hash in the
// backend). It is a re-implementation: the backend's own contract is tested in backend/src/tests.rs.

import type { DashboardData, PanelData, SlotList, TodoItem } from "../shared/types.ts";
import type { Handler } from "./fakeShell.ts";

export class FakeBackend {
  dashboards: DashboardData[];
  state: "ok" | "missing" | "unreadable" = "ok";
  reason = "";
  version = 1;
  list: SlotList = { contributions: [], unavailable: [], errors: [], plugins: [{ id: "dashboard", name: "Dashboard" }], withheld: [], notAdded: [] };
  /** Answer the next save with a conflict, as a write from elsewhere would. */
  conflictNext = false;
  /** Fail the next change with this reason. */
  failNext: string | null = null;
  limits = { maxDashboards: 9, maxPanels: 12, maxConfigKB: 16 };

  constructor(dashboards?: DashboardData[]) {
    this.dashboards = dashboards ?? [{ id: "d_first", name: "Dashboard", icon: "layout-dashboard", panels: [] }];
    if (!dashboards) {
      this.state = "missing";
    }
  }

  get v(): string {
    return this.state === "missing" ? "" : `v${this.version}`;
  }

  private written<T extends object>(out: T): T & { version: string } {
    this.state = "ok";
    this.version += 1;
    return { ...out, version: this.v };
  }

  private check(args: Record<string, unknown>): { conflict: { version: string } } | null {
    if (this.failNext !== null) {
      const why = this.failNext;
      this.failNext = null;
      throw new Error(why);
    }
    if (this.conflictNext || ("version" in args && args.version !== this.v)) {
      this.conflictNext = false;
      this.version += 1;
      return { conflict: { version: this.v } };
    }
    return null;
  }

  private panel(id: unknown): PanelData {
    const p = this.dashboards.flatMap((d) => d.panels).find((x) => x.id === id);
    if (!p) throw new Error(`No panel ${String(id)}.`);
    return p;
  }

  private items(p: PanelData): TodoItem[] {
    return (p.config.items as TodoItem[] | undefined) ?? [];
  }

  handlers(): Record<string, Handler> {
    return {
      "dashboards.read": () => ({ state: this.state, version: this.v, dashboards: this.state === "unreadable" ? [] : structuredClone(this.dashboards), limits: this.limits, ...(this.reason ? { reason: this.reason } : {}) }),
      "contributions.list": () => structuredClone(this.list),
      "dashboard.save": (a) => {
        const c = this.check(a);
        if (c) return c;
        const d = a.dashboard as DashboardData;
        const i = this.dashboards.findIndex((x) => x.id === d.id);
        if (i >= 0) this.dashboards[i] = structuredClone(d);
        else this.dashboards.push(structuredClone(d));
        return this.written({});
      },
      "dashboard.create": (a) => {
        const c = this.check(a);
        if (c) return c;
        const id = `d_${this.dashboards.length + 1}`;
        this.dashboards.push({ id, name: `Dashboard ${this.dashboards.length + 1}`, icon: "layout-dashboard", panels: [] });
        return this.written({ id });
      },
      "dashboard.delete": (a) => {
        const c = this.check(a);
        if (c) return c;
        this.dashboards = this.dashboards.filter((d) => d.id !== a.id);
        return this.written({});
      },
      "dashboards.order": (a) => {
        const c = this.check(a);
        if (c) return c;
        const ids = a.ids as string[];
        this.dashboards.sort((x, y) => ids.indexOf(x.id) - ids.indexOf(y.id));
        return this.written({});
      },
      "todo.add": (a) => {
        this.check({});
        const p = this.panel(a.instance);
        const item = { id: `t_${this.items(p).length + 1}`, text: String(a.text), done: false };
        p.config = { items: [...this.items(p), item] };
        return this.written({ item });
      },
      "todo.set": (a) => {
        this.check({});
        const p = this.panel(a.instance);
        p.config = { items: this.items(p).map((i) => (i.id === a.todo ? { ...i, done: a.done === true } : i)) };
        return this.written({});
      },
      "todo.remove": (a) => {
        this.check({});
        const p = this.panel(a.instance);
        p.config = { items: this.items(p).filter((i) => i.id !== a.todo) };
        return this.written({});
      },
      "todo.clear-done": (a) => {
        this.check({});
        const p = this.panel(a.instance);
        p.config = { items: this.items(p).filter((i) => !i.done) };
        return this.written({ cleared: 1 });
      },
    };
  }
}
