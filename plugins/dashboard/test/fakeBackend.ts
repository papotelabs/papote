// A stand-in for the Dashboard's backend (the handlers of backend/src/plugin.rs), in memory, for the
// tab's tests: the handlers the view calls, with the version check (a counter here; a hash in the
// backend). It is a re-implementation: the backend's own contract is tested in backend/src/tests.rs.

import type { DashboardData, PanelData, SlotList, TodoItem } from "../shared/types.ts";
import type { Handler } from "./fakeShell.ts";

/** The core's state of one automation, as `bindings/AutomationState.ts` writes it (times in ms). */
export interface FakeState {
  key: string;
  approved: boolean;
  hash: string;
  running?: { startedAt: number; conversation: string };
  last?: { startedAt: number; endedAt: number; ok: boolean; error?: string; conversation: string };
  nextDue?: number;
  blocked?: { reason: string; name?: string };
  skipped?: number;
}

function automationOfPanel(p: PanelData): unknown {
  return p.plugin === "dashboard" && p.panel === "note" ? p.config.automation : undefined;
}

/** A stand-in for the core's hash: it differs when the automation does. */
export function hashOf(automation: unknown): string {
  let h = 5381;
  for (const c of JSON.stringify(automation)) h = (h * 33 + (c.codePointAt(0) ?? 0)) % 4_294_967_296;
  return `h${h.toString(16)}`;
}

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
  /** Automated notes: this computer's outputs by panel, and the core's states by key. */
  outputs: Record<string, { text: string; writtenAt: string } | { unreadable: true }> = {};
  states: Record<string, FakeState> = {};
  /** The core takes no automation (the grant is missing): why. */
  unavailable: string | null = null;
  /** `outputs.read` answers at most this many outputs, and names the rest in `later`. */
  outputsAtOnce = 100;
  /** Sends the views an event (`output`, `automation`), as the backend does after an answer; the test gives the shell's. */
  emit: (name: string, data: unknown) => void = () => {};

  private send(name: string, data: unknown): void {
    const copy = structuredClone(data);
    setTimeout(() => this.emit(name, copy), 0);
  }

  constructor(dashboards?: DashboardData[]) {
    this.dashboards = dashboards ?? [{ id: "d_first", name: "Dashboard", icon: "layout-dashboard", panels: [] }];
    if (!dashboards) {
      this.state = "missing";
    }
    for (const p of this.panels()) {
      const a = automationOfPanel(p);
      if (a !== undefined) this.states[p.id] = { key: p.id, approved: false, hash: hashOf(a) };
    }
  }

  private panels(): PanelData[] {
    return this.dashboards.flatMap((d) => d.panels);
  }

  /** What happens right after a save, before it is answered (a teammate's change the core heard of first). */
  afterSave: () => void = () => {};

  /** `{ <panel id>: <hash> }` of the automated notes of `panels`, as the backend answers it. */
  private hashes(panels: PanelData[]): Record<string, string> {
    const out: Record<string, string> = {};
    for (const p of panels) {
      const a = automationOfPanel(p);
      if (a !== undefined) out[p.id] = hashOf(a);
    }
    return out;
  }

  /**
   * What a save does to the automated notes, as backend/src/switch.rs and the core's sync do: a
   * note made automated loses its text to this computer's output, one made manual gets its output
   * as its text, and each automation is listed with its hash (another hash is not approved).
   */
  private switched(before: PanelData[]): void {
    const old = new Map(before.map((p) => [p.id, p]));
    for (const p of this.panels()) {
      const was = old.get(p.id);
      const a = automationOfPanel(p);
      const wasAutomated = was !== undefined && automationOfPanel(was) !== undefined;
      if (a !== undefined && !wasAutomated) {
        const text = typeof p.config.text === "string" ? p.config.text : was?.config.text;
        delete p.config.text;
        if (typeof text === "string" && text.trim() !== "") {
          this.outputs[p.id] = { text, writtenAt: "2026-12-14T07:00:00Z" };
          this.send("output", { panel: p.id });
        }
      }
      if (a === undefined && wasAutomated) {
        const kept = this.outputs[p.id];
        if (kept && "text" in kept) p.config.text = kept.text;
        else delete p.config.text;
        delete this.outputs[p.id];
        delete this.states[p.id];
      }
      if (a !== undefined) {
        const hash = hashOf(a);
        const state = this.states[p.id];
        this.states[p.id] = state?.hash === hash ? state : { ...state, key: p.id, approved: false, hash };
      }
    }
    for (const id of Object.keys(this.states)) if (!this.panels().some((p) => p.id === id)) delete this.states[id];
    if (this.unavailable === null && Object.keys(this.states).length > 0) this.send("automation", { states: Object.values(this.states) });
  }

  /** The shell's answer to an act of the person's on an automation, as the core would give it. */
  act(act: unknown, key: unknown, hash: unknown): { ok: true; value: unknown } | { ok: false; error: { code: string | number; message: string } } {
    const state = this.states[String(key)];
    if (!state) return { ok: false, error: { code: -32001, message: "No such automation." } };
    if (act === "revoke") {
      this.states[state.key] = { key: state.key, approved: false, hash: state.hash };
      return { ok: true, value: null };
    }
    if (hash !== state.hash) return { ok: false, error: { code: "changed-since-shown", message: "The automation changed since it was shown: nothing was approved. Read its state again." } };
    state.approved = true;
    if (act !== "run") return { ok: true, value: { state: structuredClone(state) } };
    const started = state.running === undefined;
    if (started) state.running = { startedAt: Date.now(), conversation: "c_run1" };
    return { ok: true, value: { state: structuredClone(state), started } };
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
      "dashboards.read": () => ({
        state: this.state,
        version: this.v,
        dashboards: this.state === "unreadable" ? [] : structuredClone(this.dashboards),
        hashes: this.state === "unreadable" ? {} : this.hashes(this.panels()),
        limits: this.limits,
        ...(this.reason ? { reason: this.reason } : {}),
      }),
      "contributions.list": () => structuredClone(this.list),
      "dashboard.save": (a) => {
        const c = this.check(a);
        if (c) return c;
        const d = a.dashboard as DashboardData;
        const before = structuredClone(this.panels());
        const i = this.dashboards.findIndex((x) => x.id === d.id);
        if (i >= 0) this.dashboards[i] = structuredClone(d);
        else this.dashboards.push(structuredClone(d));
        this.switched(before);
        this.afterSave();
        return this.written({ hashes: this.hashes(d.panels) });
      },
      "outputs.read": (a) => {
        const panels = a.panels as string[];
        const outputs: Record<string, unknown> = {};
        const later: string[] = [];
        for (const id of panels) {
          const kept = this.outputs[id];
          if (kept === undefined) continue;
          if (Object.keys(outputs).length >= this.outputsAtOnce) later.push(id);
          else outputs[id] = structuredClone(kept);
        }
        return later.length > 0 ? { outputs, later } : { outputs };
      },
      "automation.state": (a) => {
        if (this.unavailable !== null) return { states: [], unavailable: this.unavailable };
        const keys = a.keys as string[] | undefined;
        return { states: Object.values(structuredClone(this.states)).filter((s) => keys === undefined || keys.includes(s.key)) };
      },
      "automation.stop": (a) => {
        const state = this.states[String(a.key)];
        const stopped = state?.running !== undefined;
        if (state?.running) {
          state.last = { startedAt: state.running.startedAt, endedAt: state.running.startedAt + 60_000, ok: false, error: "Stopped", conversation: state.running.conversation };
          delete state.running;
          this.send("automation", { states: [state] });
        }
        return { stopped };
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
      "panel.transfer": (a) => {
        const c = this.check(a);
        if (c) return c;
        const from = this.dashboards.find((d) => d.panels.some((p) => p.id === a.panel));
        const to = this.dashboards.find((d) => d.id === a.to);
        const moved = from?.panels.find((p) => p.id === a.panel);
        if (!from || !to || !moved || from === to) throw new Error("No such panel or dashboard.");
        from.panels = from.panels.filter((p) => p !== moved);
        // Under what is there: the backend's first-slot placing is tested in Rust.
        const row = to.panels.reduce((most, p) => Math.max(most, p.row + (p.height === "fit" ? 1 : p.height)), 1);
        to.panels.push({ ...moved, column: 1, row });
        return this.written({ id: moved.id, dashboard: to.id, column: 1, row });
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
