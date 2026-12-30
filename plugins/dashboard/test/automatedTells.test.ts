// What an automated Note tells in toasts (views/runTell.ts, views/automated.ts; plugin authoring
// guide › Failures and starts go through toasts): a run the person launched says it started, then
// how it ended, in the note's own toast; an act refused and a state or an output that could not be
// asked are toasts too, their place saying what is missing, with Retry. Nothing is drawn in red.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { DashboardData, PanelData } from "../shared/types.ts";
import { FakeBackend, hashOf, type FakeState } from "./fakeBackend.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadDashboard.ts";

const AUTO = { prompt: "Recap the news.", agent: "assistant", trigger: { kind: "daily", at: "07:30" } };
const ID = "dashboard-automation-p_n";
const NOW = new Date(2026, 11, 14, 12, 0).getTime();

let shell: FakeShell;
let backend: FakeBackend;

function note(config: Record<string, unknown> = { automation: AUTO }): PanelData {
  return { id: "p_n", plugin: "dashboard", panel: "note", title: "Markets", width: 2, height: "fit", column: 1, row: 1, config };
}

const dash = (panels: PanelData[]): DashboardData[] => [{ id: "d_1", name: "Today", icon: "kanban", panels }];

/** A backend with one automated note, approved here, in `state`. */
function automated(state: Partial<FakeState> = {}): FakeBackend {
  const b = new FakeBackend(dash([note()]));
  b.states.p_n = { key: "p_n", approved: true, hash: hashOf(AUTO), ...state };
  return b;
}

async function start(b: FakeBackend, change: (handlers: Record<string, Handler>) => void = () => {}): Promise<void> {
  backend = b;
  const handlers = b.handlers();
  change(handlers);
  shell = new FakeShell(handlers);
  shell.acts = (act, key, hash) => b.act(act, key, hash);
  b.emit = (name, data) => shell.viewEvent(name, data);
  shell.install();
  vi.resetModules();
  await import("../views/dashboard.ts");
  shell.init();
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** Makes the handler `name` throw while the answered `broken.on` and `when` holds of its args. */
function breaking(handlers: Record<string, Handler>, name: string, when: (a: Record<string, unknown>) => boolean = () => true): { on: boolean } {
  const real = handlers[name];
  if (!real) throw new Error(`no ${name}`);
  const broken = { on: true };
  handlers[name] = (a) => {
    if (broken.on && when(a)) throw new Error("the backend is restarting");
    return real(a);
  };
  return broken;
}

const press = async (n: Node, name = "press", payload: unknown = null) => {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
};
const type = (n: Node, value: string) => shell.post({ t: "event", node: n.id, name: "input", payload: { value }, seq: 1 });
const button = (text: string) => shell.buttons(text)[0] as Node;
const cell = () => shell.textOf(shell.one("ui-grid-cell", { key: "p_n" }));
const told = () => shell.toasts().map((t) => [t.id, t.tone, t.text]);

/** The core says the run going on ended: `ok`, or failed with `error`. */
async function runEnds(ok: boolean, error?: string): Promise<void> {
  const state = backend.states.p_n as FakeState;
  const startedAt = state.running?.startedAt ?? NOW;
  backend.states.p_n = { key: "p_n", approved: true, hash: state.hash, last: { startedAt, endedAt: startedAt + 60_000, ok, conversation: "c_run1", ...(error === undefined ? {} : { error }) } };
  shell.viewEvent("automation", { states: [backend.states.p_n] });
  await shell.settle();
}

beforeEach(() => {
  vi.useRealTimers();
  vi.spyOn(Date, "now").mockReturnValue(NOW);
});

afterEach(() => {
  vi.restoreAllMocks();
});

describe("a run the person launched", () => {
  it("says it started, then that the note was updated, in the note's own toast; later runs tell nothing", async () => {
    await start(automated());
    await press(button("Run now"));
    expect(told()).toEqual([[ID, "neutral", "Markets: run started"]]);
    await runEnds(true);
    expect(told()).toEqual([[ID, "neutral", "Markets: run started"], [ID, undefined, "Markets updated"]]);
    // A run Papote starts by itself is the panel's status line alone.
    await runEnds(false, "Turn cap reached");
    expect(told()).toHaveLength(2);
    expect(cell()).toContain("Turn cap reached.");
  });

  it("says why it failed, in the danger tone, in the place of its start", async () => {
    await start(automated());
    await press(button("Run now"));
    await runEnds(false, "Turn cap reached: 100 of 100 steps");
    expect(told().at(-1)).toEqual([ID, "danger", "Markets: the run failed: Turn cap reached: 100 of 100 steps"]);
    await press(button("Run now"));
    await runEnds(false);
    expect(told().at(-1)).toEqual([ID, "danger", "Markets: the run failed."]);
    expect(shell.reds()).toEqual([]);
  });

  it("says a run the person stopped as stopped, not as a failure", async () => {
    await start(automated());
    await press(button("Run now"));
    await press(button("Stop"));
    expect(told()).toEqual([[ID, "neutral", "Markets: run started"], [ID, undefined, "Markets: run stopped"]]);
    // The panel's status line still says what the core says of it.
    expect(cell()).toContain("Stopped.");
  });

  it("says a run was going already, when the core says so of a press", async () => {
    await start(automated());
    // A run started elsewhere that this page has not heard of yet.
    (backend.states.p_n as FakeState).running = { startedAt: NOW - 1000, conversation: "c_run0" };
    await press(button("Run now"));
    expect(told()).toEqual([[ID, undefined, "A run was going already."]]);
    await runEnds(true);
    expect(told()).toHaveLength(1);
  });
});

describe("an act that was refused", () => {
  it("tells a run the core refused, a stop that failed and a turn off that failed, each in the note's toast", async () => {
    let stop = { on: true };
    await start(automated(), (h) => { stop = breaking(h, "automation.stop"); });
    shell.acts = () => ({ ok: false, error: { code: -32001, message: "No such automation." } });
    await press(button("Run now"));
    expect(told()).toEqual([[ID, "danger", expect.stringMatching(/^Could not do it: .*No such automation\.$/)]]);
    await press(shell.one("ui-icon-button", { label: "Actions for Markets" }));
    await press(shell.one("ui-menu-item", { label: "Turn off on this computer" }), "select");
    expect(told()).toHaveLength(2);
    expect(told().at(-1)).toEqual([ID, "danger", expect.stringMatching(/^Could not do it: .*No such automation\.$/)]);

    // A stop the backend did not take; the run then ends by itself, failed: told as a failure.
    shell.acts = (act, key, hash) => backend.act(act, key, hash);
    await press(button("Run now"));
    await press(button("Stop"));
    expect(told().at(-1)).toEqual([ID, "danger", "Could not do it: the backend is restarting"]);
    await runEnds(false, "Stopped");
    expect(told().at(-1)).toEqual([ID, "danger", "Markets: the run failed: Stopped"]);
    expect(stop.on).toBe(true);
    expect(cell()).not.toContain("Could not do it");
    expect(shell.reds()).toEqual([]);
    expect(shell.all("ui-text", { tone: "warning" })).toEqual([]);
  });
});

describe("what could not be asked", () => {
  it("says a state not loaded with Retry, why in a toast, and asks again for the person", async () => {
    let broken = { on: true };
    await start(automated(), (h) => { broken = breaking(h, "automation.state"); });
    const why = [expect.objectContaining({ id: "dashboard-automation-states", tone: "danger", text: "Could not read the automated notes' states: the backend is restarting", action: { label: "Retry" } })];
    expect(shell.toasts()).toEqual(why);
    expect([shell.one("ui-status").props.state, shell.textOf(shell.one("ui-status"))]).toEqual(["idle", "Not loaded"]);
    expect(cell()).toContain("Its state on this computer is not loaded. Retry");
    expect(button("Run now").props.disabled).toBe(true);
    // Shown again, the tab asks again by itself: the same failure is not told twice.
    shell.context([]);
    await shell.settle();
    expect(shell.toasts()).toHaveLength(1);
    await press(button("Retry"));
    expect(shell.toasts()).toEqual([...why, ...why]);
    broken.on = false;
    shell.pressToast("dashboard-automation-states");
    await shell.settle();
    expect(shell.textOf(shell.one("ui-status"))).toBe("Never run");
    expect(shell.all("ui-button").some((n) => shell.textOf(n) === "Retry")).toBe(false);
    expect(shell.text()).not.toContain("restarting");
  });

  it("says an output not loaded with Retry, and reads it again for the person", async () => {
    const b = automated();
    b.outputs.p_n = { text: "Kept", writtenAt: "2026-12-14T06:31:04Z" };
    let broken = { on: true };
    await start(b, (h) => { broken = breaking(h, "outputs.read"); });
    expect(cell()).toContain("Output not loaded Retry");
    await press(button("Retry"));
    expect(told()).toEqual(new Array(2).fill(["dashboard-outputs", "danger", "Could not read the automated notes' outputs: the backend is restarting"]));
    broken.on = false;
    shell.pressToast("dashboard-outputs");
    await shell.settle();
    expect(shell.one("ui-markdown").props.text).toBe("Kept");
    expect(shell.reds()).toEqual([]);
  });

  it("tells a state that could not be read after the form's save: nothing is approved, and the page's own ask then draws it", async () => {
    await start(new FakeBackend(dash([note({ text: "# Hi" })])), (h) => { breaking(h, "automation.state", (a) => a.keys !== undefined); });
    await shell.choose("Markets", "Have an agent write it…");
    type(shell.one("ui-text-area", { label: "Prompt" }), "Recap the news.");
    await press(button("Save"));
    expect(told()).toEqual([["dashboard-automation-states", "danger", "Could not read the automated notes' states: the backend is restarting"]]);
    expect(shell.sent("automation")).toEqual([]);
    expect(shell.textOf(shell.one("ui-status"))).toBe("Not running here");
    expect(shell.text()).not.toContain("restarting");
  });
});

describe("the automation form when its save fails", () => {
  it("tells why in the save's toast and stays, for Save and for Make it a manual note", async () => {
    await start(automated());
    await press(button("Edit automation"));
    type(shell.one("ui-text-area", { label: "Prompt" }), "Recap the sports news.");
    backend.failNext = "disk full";
    await press(button("Save"));
    expect(told()).toEqual([["dashboard-save", "danger", "Could not save the note: disk full"]]);
    backend.failNext = "disk full";
    await press(button("Make it a manual note"));
    expect(told()).toHaveLength(2);
    expect(shell.all("ui-text-area", { label: "Prompt" })).toHaveLength(1);
    expect(shell.sent("automation")).toEqual([]);
    expect(shell.reds()).toEqual([]);
    await press(button("Make it a manual note"));
    expect(shell.all("ui-status")).toEqual([]);
    expect(told()).toHaveLength(2);
  });
});
