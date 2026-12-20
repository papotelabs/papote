// What the Dashboard tab does when something fails (views/failures.ts; plugin authoring guide ›
// Failures and starts go through toasts): the failure is a danger toast with the backend's words
// (and Retry for a read), its place says what is missing in the muted colour with Retry, and
// nothing of it is drawn in red. A save that runs on says so, then how it ended, in one toast.

import { beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { SLOW_MS } from "@papote/plugin/view";
import { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";

let shell: FakeShell;
let backend: FakeBackend;

/** Starts the tab on `b`, its handlers changed by `change` first. */
async function start(b: FakeBackend, change: (handlers: Record<string, Handler>) => void = () => {}): Promise<void> {
  backend = b;
  const handlers = b.handlers();
  change(handlers);
  shell = new FakeShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Makes the handler `name` throw `why` while the answered `broken.on`. */
function breaking(handlers: Record<string, Handler>, name: string, why: string, on = true): { on: boolean } {
  const real = handlers[name];
  if (!real) throw new Error(`no ${name}`);
  const broken = { on };
  handlers[name] = (a) => {
    if (broken.on) throw new Error(why);
    return real(a);
  };
  return broken;
}

function panel(id: string, plugin: string, kind: string, at: [number, number, number, PanelData["height"]], config: Record<string, unknown> = {}): PanelData {
  const [column, row, width, height] = at;
  return { id, plugin, panel: kind, title: kind === "todos" ? "Todos" : kind, width, height, column, row, config };
}

const dash = (id: string, name: string, panels: PanelData[] = []): DashboardData => ({ id, name, icon: "kanban", panels });
const todos = () => panel("p_t", "dashboard", "todos", [1, 1, 1, 3], { items: [] });
const runs = () => panel("p_r", "runner", "runs", [1, 1, 2, 3], { tab: "ci" });

/** A backend whose Runner plugin lends the `runs` panel. */
function lending(dashboards: DashboardData[]): FakeBackend {
  const b = new FakeBackend(dashboards);
  b.list = { ...b.list, contributions: [{ plugin: "runner", id: "runs", title: "Runs", priority: 0, entry: {} }], plugins: [...b.list.plugins, { id: "runner", name: "Runner" }] };
  return b;
}

const press = async (n: Node, name = "press", payload: unknown = null) => {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
};
const type = (n: Node, value: string, seq = 1) => shell.post({ t: "event", node: n.id, name: "input", payload: { value }, seq });
const last = () => shell.toasts().at(-1);
const retries = () => shell.all("ui-button").filter((n) => shell.textOf(n) === "Retry");

beforeEach(() => {
  vi.useRealTimers();
});

describe("the page when the dashboards cannot be read", () => {
  const WHY = "Could not read this workspace's dashboards: the backend is restarting";

  it("tells it in a toast with Retry, and says Dashboards not loaded in its place", async () => {
    let broken = { on: true };
    await start(new FakeBackend([dash("d_1", "Today")]), (h) => { broken = breaking(h, "dashboards.read", "the backend is restarting"); });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-read", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.one("ui-empty").props).toEqual({ title: "Dashboards not loaded" });
    expect(shell.all("ui-spinner")).toEqual([]);
    expect(shell.text()).not.toContain("restarting");
    expect(shell.reds()).toEqual([]);
    // The tab shown again reads again by itself: the same failure is not told twice.
    shell.context([]);
    await shell.settle();
    expect(shell.toasts()).toHaveLength(1);
    // The person's Retry tells it again, in the place of its toast.
    await press(shell.byText("ui-button", "Retry"));
    expect(shell.toasts().map((t) => t.id)).toEqual(["dashboard-read", "dashboard-read"]);
    broken.on = false;
    shell.pressToast("dashboard-read");
    await shell.settle();
    expect(shell.all("ui-empty")).toEqual([]);
    expect(shell.one("ui-tab").props.label).toBe("Today");
  });

  it("keeps the page when a later read fails, with no line about it, and tells a new failure only", async () => {
    let broken = { on: false };
    await start(new FakeBackend([dash("d_1", "Today", [todos()])]), (h) => { broken = breaking(h, "dashboards.read", "the backend is restarting", false); });
    broken.on = true;
    shell.viewEvent("changed", { version: "v9" });
    await shell.settle();
    expect(shell.told("danger")).toEqual([WHY]);
    shell.viewEvent("changed", { version: "v9" });
    await shell.settle();
    expect(shell.toasts()).toHaveLength(1);
    expect(shell.one("ui-tab").props.label).toBe("Today");
    expect(shell.one("ui-grid-cell", { key: "p_t" })).toBeTruthy();
    expect(shell.text()).not.toContain("restarting");
    expect(shell.reds()).toEqual([]);
    // Read again, then failing again: a new failure, told.
    broken.on = false;
    shell.viewEvent("changed", { version: "v9" });
    await shell.settle();
    broken.on = true;
    shell.viewEvent("changed", { version: "v9" });
    await shell.settle();
    expect(shell.told("danger")).toEqual([WHY, WHY]);
  });
});

describe("the lent panels when their list cannot be asked", () => {
  it("tells it in a toast with Retry; the panel and the chooser say what is missing, with Retry", async () => {
    let broken = { on: true };
    await start(lending([dash("d_1", "Today", [runs()])]), (h) => { broken = breaking(h, "contributions.list", "the core is busy"); });
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-list", tone: "danger", text: "Could not ask which plugins lend panels: the core is busy", action: { label: "Retry" } })]);
    expect(shell.textOf(shell.one("ui-grid-cell", { key: "p_r" }))).toContain("Panel not loaded Retry");
    await press(shell.byText("ui-button", "Add a panel"));
    const chooser = shell.one("ui-popover", { open: true });
    expect(shell.textOf(chooser)).toContain("Panels of other plugins not loaded Retry");
    // The Dashboard's own panels are still offered.
    expect(shell.one("ui-listbox", { label: "Dashboard" })).toBeTruthy();
    expect(shell.text()).not.toContain("busy");
    expect(shell.all("ui-text", { tone: "warning" })).toEqual([]);
    expect(shell.reds()).toEqual([]);
    // Retry in the panel asks again for the person: failing still, it is told again.
    expect(retries()).toHaveLength(2);
    await press(retries()[0] as Node);
    expect(shell.toasts().map((t) => t.id)).toEqual(["dashboard-list", "dashboard-list"]);
    broken.on = false;
    await press(retries().at(-1) as Node);
    expect(shell.one("ui-slot").props.contribution).toBe("runner.runs");
    expect(shell.textOf(shell.one("ui-popover", { open: true }))).not.toContain("not loaded");
    expect(shell.one("ui-listbox", { label: "Runner" })).toBeTruthy();
    expect(retries()).toEqual([]);
  });

  it("asks again from the toast's own Retry", async () => {
    let broken = { on: true };
    await start(lending([dash("d_1", "Today", [runs()])]), (h) => { broken = breaking(h, "contributions.list", "the core is busy"); });
    broken.on = false;
    shell.pressToast("dashboard-list");
    await shell.settle();
    expect(shell.one("ui-slot").props.contribution).toBe("runner.runs");
    expect(shell.toasts()).toHaveLength(1);
  });
});

describe("a change that was not saved", () => {
  const LAYOUT = "Could not save the layout: disk full The dashboard shows the last saved layout.";

  it("tells a dashboard not created, a panel not moved and a dashboard not deleted, each in the save's toast, and goes nowhere", async () => {
    await start(new FakeBackend([dash("d_1", "Today", [todos()]), dash("d_2", "Later")]));
    backend.failNext = "disk full";
    shell.viewEvent("new-dashboard");
    await shell.settle();
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-save", tone: "danger", text: LAYOUT })]);
    expect(last()?.action).toBeUndefined();
    expect(shell.sent("navigate")).toEqual([]);
    backend.failNext = "disk full";
    await press(shell.one("ui-icon-button", { label: "Edit Todos: size, place, removal" }));
    await press(shell.one("ui-menu-item", { label: "Later" }), "select");
    // No toast says it moved.
    expect(shell.toasts().map((t) => [t.id, t.tone, t.text])).toEqual([["dashboard-save", "danger", LAYOUT], ["dashboard-save", "danger", LAYOUT]]);
    expect(backend.dashboards.map((d) => d.panels.length)).toEqual([1, 0]);
    const remove = async () => {
      await press(shell.one("ui-page-toolbar", { label: "Dashboard actions" }), "press", { key: "delete" });
      await press(shell.one("ui-confirm", { open: true }), "confirm");
    };
    backend.failNext = "disk full";
    await remove();
    expect(shell.told("danger")).toEqual([LAYOUT, LAYOUT, LAYOUT]);
    expect(backend.dashboards).toHaveLength(2);
    expect(shell.text()).not.toContain("disk full");
    expect(shell.reds()).toEqual([]);
    // Done again, it is saved, and says nothing.
    await remove();
    expect(backend.dashboards.map((d) => d.id)).toEqual(["d_2"]);
    expect(shell.toasts()).toHaveLength(3);
  });

  it("tells a name that is empty or not saved, and keeps the dialog open with no line of its own", async () => {
    await start(new FakeBackend([dash("d_1", "Today")]));
    shell.viewEvent("rename-dashboard");
    await shell.settle();
    const dialog = shell.one("ui-form-dialog", { open: true });
    type(shell.one("ui-text-field", { label: "Name" }), "  ");
    await press(dialog, "submit");
    expect(last()).toMatchObject({ id: "dashboard-save", tone: "danger", text: "A dashboard needs a name." });
    expect(shell.calls.some((c) => c.handler === "dashboard.save")).toBe(false);
    type(shell.one("ui-text-field", { label: "Name" }), "Now", 2);
    backend.failNext = "disk full";
    await press(dialog, "submit");
    expect(last()).toMatchObject({ id: "dashboard-save", tone: "danger", text: "Could not save the name and icon: disk full" });
    expect(shell.one("ui-form-dialog", { open: true }).props.error).toBeUndefined();
    await press(dialog, "submit");
    expect(shell.all("ui-form-dialog")).toEqual([]);
    expect(backend.dashboards[0]?.name).toBe("Now");
    expect(shell.toasts()).toHaveLength(2);
  });

  it("tells a note that was not saved and keeps its editor; a lent panel's refusal goes to that panel alone", async () => {
    const note = panel("p_n", "dashboard", "note", [3, 1, 2, "fit"], { text: "# Hi" });
    await start(lending([dash("d_1", "Today", [runs(), note])]));
    await press(shell.byText("ui-button", "Edit text"));
    type(shell.one("ui-text-area"), "New text");
    backend.failNext = "disk full";
    await press(shell.byText("ui-button", "Save"));
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-save", tone: "danger", text: "Could not save the note: disk full" })]);
    expect(shell.all("ui-text-area")).toHaveLength(1);
    expect(shell.reds()).toEqual([]);
    // The lending plugin's view asked: it is answered, and tells its own person.
    backend.failNext = "disk full";
    const slot = shell.one("ui-slot");
    await press(slot, "config", { request: "r1", config: { tab: "main" } });
    expect(shell.sent("command").at(-1)).toMatchObject({ node: slot.id, name: "config-result", args: { request: "r1", error: "disk full" } });
    await press(slot, "config", { request: "r2", config: { big: "y".repeat(20_000) } });
    expect(shell.sent("command").at(-1)).toMatchObject({ args: { request: "r2", error: expect.stringContaining("16 kB at most") } });
    expect(shell.toasts()).toHaveLength(1);
  });
});

describe("a save that runs on", () => {
  it("says it started only once it has run for a while, then how it ended, in the same toast", async () => {
    let answer: () => void = () => {};
    await start(lending([dash("d_1", "Today", [runs(), panel("p_t", "dashboard", "todos", [3, 1, 1, 3], { items: [] })])]), (h) => {
      const save = h["dashboard.save"];
      if (!save) throw new Error("no dashboard.save");
      h["dashboard.save"] = (a) => new Promise((resolve) => { answer = () => resolve(Promise.resolve().then(() => save(a))); });
    });
    // The timers are the test's from here: the save is held, and time moves when the test says.
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"], now: Date.now() });
    // `ms` pass, then enough 1 ms turns for an answer and the read that follows it to come and go
    // (a timer set while the clock ticks is due 1 ms later).
    const turn = async (ms = 0): Promise<void> => {
      await vi.advanceTimersByTimeAsync(ms);
      for (let i = 0; i < 12; i += 1) await vi.advanceTimersByTimeAsync(1);
    };
    const told = () => shell.toasts().map((t) => [t.id, t.tone, t.text]);
    shell.event(shell.one("ui-grid"), "resize", { key: "p_t", columns: 2, rows: 3 });
    await turn();
    expect(shell.calls.at(-1)?.handler).toBe("dashboard.save");
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([]);
    await turn(SLOW_MS / 2);
    expect(told()).toEqual([["dashboard-save", "neutral", "Saving the dashboard…"]]);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["dashboard-save", undefined, "Dashboard saved"]);
    expect(told()).toHaveLength(2);

    // A save that ends sooner says nothing.
    shell.event(shell.one("ui-grid"), "resize", { key: "p_t", columns: 1, rows: 3 });
    await turn();
    answer();
    await turn();
    await turn(SLOW_MS);
    expect(told()).toHaveLength(2);

    // One that fails after its start was told takes the start's place, even a lent panel's.
    backend.failNext = "disk full";
    shell.event(shell.one("ui-slot"), "config", { request: "r1", config: { tab: "main" } });
    await turn(SLOW_MS);
    expect(told().at(-1)).toEqual(["dashboard-save", "neutral", "Saving the dashboard…"]);
    answer();
    await turn();
    expect(told().at(-1)).toEqual(["dashboard-save", "danger", "Could not save the layout: disk full The dashboard shows the last saved layout."]);
    expect(shell.sent("command").at(-1)).toMatchObject({ args: { request: "r1", error: "disk full" } });
    expect(shell.refused).toEqual([]);
  });
});

describe("the conversation panels when their list cannot be read", () => {
  const WHY = "Could not read the conversations: the core is busy";

  it("tells a new failure, rings the bell once when it repeats, then says no more until Retry", async () => {
    const down = { on: true };
    const needsYou: PanelData = { id: "p_n", plugin: "dashboard", panel: "needs-you", title: "Needs you", width: 2, height: "fit", column: 1, row: 1, config: {} };
    await start(new FakeBackend([dash("d_1", "Today", [needsYou])]), (h) => {
      h["conversations.list"] = () => {
        if (down.on) throw new Error("the core is busy");
        return { conversations: [], total: 0, caps: { maxStepsPerTurn: 40, maxCostPerTurn: 0 } };
      };
    });
    const changed = async () => {
      shell.viewEvent("conversations.changed");
      await shell.settle();
    };
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "dashboard-conversations", tone: "danger", text: WHY, action: { label: "Retry" } })]);
    expect(shell.sent("notify")).toEqual([]);
    expect(shell.textOf(shell.one("ui-grid-cell", { key: "p_n" }))).toContain("Conversations not loaded Retry");
    expect(shell.text()).not.toContain("busy");
    expect(shell.reds()).toEqual([]);
    // The core's next change reads again by itself: failing still, the bell gets it, once.
    await changed();
    expect(shell.told("danger")).toEqual([WHY, WHY]);
    expect(shell.sent("notify").map((n) => n.title)).toEqual([WHY]);
    await changed();
    await changed();
    expect(shell.toasts()).toHaveLength(2);
    expect(shell.sent("notify")).toHaveLength(1);
    // The person's Retry, in the panel or on the toast, is answered each time.
    await press(shell.byText("ui-button", "Retry"));
    shell.pressToast("dashboard-conversations");
    await shell.settle();
    expect(shell.toasts()).toHaveLength(4);
    expect(shell.sent("notify")).toHaveLength(1);
    // Read at last, then failing anew: told as a new failure.
    down.on = false;
    await changed();
    expect(shell.one("ui-empty").props.title).toBe("Nothing waits on you");
    down.on = true;
    await changed();
    expect(shell.toasts()).toHaveLength(5);
  });
});
