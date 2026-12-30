// The Dashboard panel Runs (views/panel/runs.ts, runsModel.ts): which runs it lists and in what
// order, each row's words and address, then the panel in a stand-in shell: rows opening their run
// in the Runner tab, read-only, reading again on the backend's events, and its empty and failed
// states.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";
import { FakeBackend, type FakeRun, type FakeScript } from "./backend.ts";
import type { Handler, Node } from "./fakeShell.ts";
import "./loadRuns.ts";
import { asRun, type Run } from "../views/model.ts";
import { ENDED_SHOWN, columnsOf, narrow, panelRuns, rowDuration, rowText, runHref } from "../views/panel/runsModel.ts";
import { strings } from "../views/strings.ts";

const w = strings("en");
const MIN = 60_000;
const NOW = new Date(2026, 11, 6, 10, 40).getTime();

function run(v: Partial<FakeRun> & { title?: string }): Run {
  const { title, ...rest } = v;
  const owner = title ? { kind: "agent", title } : (rest.owner ?? { kind: "person" });
  const r = asRun({ id: "x_1", script: "dev", state: "running", pid: 1, startedAt: NOW - 12 * MIN, ...rest, owner });
  if (!r) throw new Error("not a run");
  return r;
}

describe("the runs it lists", () => {
  it("puts the live runs first, then the ended ones, each newest first, once each", () => {
    const runs = [
      run({ id: "x_1", state: "succeeded", startedAt: NOW - 60 * MIN, endedAt: NOW - 50 * MIN }),
      run({ id: "x_2", state: "running", startedAt: NOW - 40 * MIN }),
      run({ id: "x_3", state: "failed", startedAt: NOW - 30 * MIN, endedAt: NOW - 29 * MIN }),
      run({ id: "x_4", state: "stopping", startedAt: NOW - 5 * MIN }),
      run({ id: "x_3", state: "failed", startedAt: NOW - 30 * MIN, endedAt: NOW - 29 * MIN }),
    ];
    expect(panelRuns(runs).map((r) => r.id)).toEqual(["x_4", "x_2", "x_3", "x_1"]);
  });

  it("keeps every live run but only the last ended ones", () => {
    const ended = Array.from({ length: ENDED_SHOWN + 5 }, (_, i) => run({ id: `x_${i + 10}`, state: "stopped", startedAt: NOW - (i + 2) * MIN, endedAt: NOW - (i + 1) * MIN }));
    const live = Array.from({ length: 15 }, (_, i) => run({ id: `x_${i + 100}`, startedAt: NOW - i * MIN }));
    const shown = panelRuns([...ended, ...live]);
    expect(shown).toHaveLength(15 + ENDED_SHOWN);
    expect(shown.at(-1)?.id).toBe(`x_${ENDED_SHOWN + 9}`);
  });
});

describe("a row's words and address", () => {
  it("says who started a live run, and how long it has run", () => {
    expect(rowText(run({}), w, NOW)).toBe("running · started by you");
    expect(rowText(run({ title: "Storybook for the Button" }), w, NOW)).toBe("running · an agent: Storybook for the Button");
    expect(rowText(run({ owner: { kind: "agent" } }), w, NOW)).toBe("running · an agent");
    expect(rowText(run({ state: "stopping" }), w, NOW)).toBe("stopping · started by you");
    // A live run's length is a `ui-time` the shell counts, so the model gives no text for it.
    expect(rowDuration(run({}), w)).toBe("");
  });

  it("says when an ended run ended, a failed one's exit code, and how long it took", () => {
    const at = new Date(2026, 11, 6, 9, 50).getTime();
    const failed = run({ state: "failed", startedAt: at - 8000, endedAt: at, exitCode: 2 });
    expect(rowText(failed, w, NOW)).toBe(`failed ${w.when(at, NOW)} · exit code 2`);
    expect(rowDuration(failed, w)).toBe("8 sec");
    const ok = run({ state: "succeeded", startedAt: at - 48_000, endedAt: at, exitCode: 0 });
    expect(rowText(ok, w, NOW)).toBe(`succeeded ${w.when(at, NOW)}`);
    expect(rowDuration(ok, w)).toBe("48 sec");
  });

  it("says a run ended when Papote restarted, as History does", () => {
    const at = new Date(2026, 11, 6, 9, 50).getTime();
    const lost = { ...run({ state: "stopped", startedAt: at - MIN, endedAt: at }), endedOnRestart: true };
    expect(rowText(lost, w, NOW)).toBe(`ended ${w.when(at, NOW)}, when Papote restarted`);
  });

  it("says Papote stopped a run whose worktree ended, read from the core's stoppedBy", () => {
    const at = new Date(2026, 11, 6, 9, 50).getTime();
    const ended = asRun({ id: "x_5", script: "preview", state: "stopped", startedAt: at - MIN, endedAt: at, worktree: ".papote/work/a", stoppedBy: "worktree-end" });
    expect(ended?.stoppedBy).toBe("worktree-end");
    if (!ended) throw new Error("not a run");
    expect(rowText(ended, w, NOW)).toBe(`Stopped ${w.when(at, NOW)}: worktree ended`);
    expect(rowText(ended, w, NOW, true)).toBe(`stopped ${w.when(at, NOW)}`);
    // A value this version does not know reads as a plain stop.
    expect(asRun({ id: "x_6", script: "a", state: "stopped", startedAt: 1, stoppedBy: "later" })?.stoppedBy).toBeNull();
  });

  it("says only the state and time in a brief row", () => {
    const at = new Date(2026, 11, 6, 9, 50).getTime();
    expect(rowText(run({ title: "Storybook for the Button" }), w, NOW, true)).toBe("running");
    expect(rowText(run({ state: "failed", startedAt: at - 8000, endedAt: at, exitCode: 2 }), w, NOW, true)).toBe(`failed ${w.when(at, NOW)}`);
    const lost = { ...run({ state: "stopped", startedAt: at - MIN, endedAt: at }), endedOnRestart: true };
    expect(rowText(lost, w, NOW, true)).toBe(`stopped ${w.when(at, NOW)}`);
  });

  it("opens the run in the Runner tab", () => {
    expect(runHref(run({ id: "x_7", script: "dev server" }))).toBe("papote:runner?script=dev+server&run=x_7");
  });
});

describe("the panel's width", () => {
  it("reads the columns as untrusted, and drops the duration only in one compact column", () => {
    expect([1, 2, 4].map((c) => columnsOf({ columns: c }))).toEqual([1, 2, 4]);
    for (const c of [0, 5, 1.5, "2", null]) expect(columnsOf({ columns: c })).toBe(1);
    expect(narrow(1, "compact")).toBe(true);
    expect(narrow(2, "compact")).toBe(false);
    expect(narrow(1, "regular")).toBe(false);
  });
});

class PanelShell extends CommonFakeShell {
  init(size = "regular"): void {
    this.initView("dashboard.panel", { instance: "p_1", dashboard: "d_1", columns: 2, rows: 3, config: {} }, size);
  }

  /** The person gave the panel `columns` columns. */
  resize(columns: number): void {
    this.sendContext({ instance: "p_1", dashboard: "d_1", columns, rows: 3, config: {} });
  }
}

let shell: PanelShell;
/** Whether the panel of `shell` is still running. */
let running = false;

/**
 * Disposes the panel open, as the dashboard does when it goes: its poller stops. Left running, each
 * panel's timer (a minute, READ_MS in views/panel/runs.ts) outlived the test file.
 */
async function close(): Promise<void> {
  if (!running) return;
  running = false;
  shell.post({ t: "dispose" });
  await shell.settle();
}

afterEach(close);

async function open(handlers: Record<string, Handler>, size = "regular"): Promise<void> {
  await close();
  shell = new PanelShell(handlers);
  shell.install();
  vi.resetModules();
  await import("../views/panel/runs.ts");
  running = true;
  shell.init(size);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function send(n: Node, name: string, payload: unknown): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
}

/** The panel's body, under the Open Runner link. */
function body(): Node {
  const root = shell.nodes.get(shell.nodes.get("~")?.children[0] ?? "");
  const b = shell.nodes.get(root?.children[1] ?? "");
  if (!b) throw new Error("no body");
  return b;
}

/** The rows of the runs, in order. */
function rows(): Node[] {
  return body().children.map((c) => shell.nodes.get(c) as Node);
}

/** What a row says about its run: the run its link opens, and its badge's state (the shell draws the icon from it). */
function shown(r: Node): { href: unknown; state: unknown } {
  const walk = [...shell.walk(r.id)];
  return { href: walk.find((n) => n.tag === "ui-link")?.props.href, state: walk.find((n) => n.tag === "ui-status")?.props.state };
}

const dev: FakeScript = { name: "dev", command: "pnpm dev" };
const build: FakeScript = { name: "build", command: "pnpm build" };

/** dev running, started by you; build failed with code 2. */
function backend(): FakeBackend {
  const b = new FakeBackend([dev, build]);
  const now = Date.now();
  b.runs.push(
    { id: "x_1", script: "build", owner: { kind: "person" }, state: "failed", pid: 2, startedAt: now - 20 * MIN, endedAt: now - 20 * MIN + 8000, exitCode: 2 },
    { id: "x_2", script: "dev", owner: { kind: "person" }, state: "running", pid: 3, startedAt: now - 12 * MIN },
  );
  return b;
}

describe("the panel", () => {
  it("lists the running script first, then the failed run, with an Open Runner link and no action", async () => {
    await open(backend().handlers());
    expect(rows().map(shown)).toEqual([
      { href: "papote:runner?script=dev&run=x_2", state: "running" },
      { href: "papote:runner?script=build&run=x_1", state: "failed" },
    ]);
    const [live, failed] = rows();
    if (!live || !failed) throw new Error("no rows");
    expect(shell.textOf(live)).toContain("running · started by you");
    // The live run's length is a `ui-time` from its start, kept by the shell.
    expect(shell.all("ui-time").map((t) => [t.props.mode, typeof t.props.at])).toEqual([["duration", "number"]]);
    expect(shell.textOf(failed)).toMatch(/failed .* · exit code 2/);
    expect(shell.textOf(failed)).toContain("8 sec");
    expect(shell.byText("ui-link", "Open Runner").props.href).toBe("papote:runner");
    expect(shell.byText("ui-link", "build").props.href).toBe("papote:runner?script=build&run=x_1");
    expect(shell.all("ui-icon-button")).toEqual([]);
    expect(shell.all("ui-button")).toEqual([]);
    expect(shell.sent("navigate")).toEqual([]);
    expect(shell.calls.map((c) => c.handler)).toEqual(["runs"]);
  });

  it("opens a row's run on Enter or a double-click, as its link does, and nothing for a row it does not show", async () => {
    await open(backend().handlers());
    const list = shell.one("ui-item-list");
    expect(list.events).toContain("activate");
    // The second row's key, as the shell sends it back.
    const key = rows()[1]?.props.key;
    await send(list, "activate", { key });
    expect(shell.sent("navigate")).toEqual([{ t: "navigate", route: "papote:runner?script=build&run=x_1" }]);
    expect(shown(rows()[1] as Node).href).toBe("papote:runner?script=build&run=x_1");
    // A key of no row drawn goes nowhere: the address is a row's own, never the event's.
    await send(list, "activate", { key: "papote:settings" });
    expect(shell.sent("navigate")).toHaveLength(1);
    expect(shell.calls.map((c) => c.handler)).toEqual(["runs"]);
  });

  it("never reads the core's runs through scripts, which the host refuses a lent view", async () => {
    // As the real backend answers a lent view: `scripts` carries the host's refusal, `runs`
    // what the plugin's timer last read.
    const refusal = "the plugin's view runs does not act for the person (its manifest entry has no `actsForPerson: true`)";
    const listing = { file: { state: "read", version: "1", path: ".papote/runner/runner.json", problem: null }, scripts: [], runs: [], runsProblem: refusal };
    let runs: unknown[] = [];
    await open({ scripts: () => listing, runs: () => ({ runs }) });
    expect(shell.one("ui-empty").props.title).toBe("No runs yet");
    expect(shell.text()).not.toContain("does not act for the person");
    runs = [{ id: "x_5", script: "dev", owner: { kind: "person" }, state: "stopping", pid: 4242, startedAt: Date.now() - MIN }];
    shell.viewEvent("history.changed", { script: "dev" });
    await shell.settle();
    expect(rows().map(shown)).toEqual([{ href: "papote:runner?script=dev&run=x_5", state: "stopping" }]);
  });

  it("reads the runs again when one ends or starts, and draws only what changed", async () => {
    const b = backend();
    await open(b.handlers());
    const run = b.runs.find((r) => r.id === "x_2");
    if (!run) throw new Error("no run");
    run.state = "stopped";
    run.endedAt = Date.now();
    shell.viewEvent("run.ended", { run });
    await shell.settle();
    expect(rows().map((r) => shown(r).state)).toEqual(["stopped", "failed"]);
    b.runs.push({ id: "x_3", script: "build", owner: { kind: "agent" }, state: "running", pid: 4, startedAt: Date.now() });
    shell.viewEvent("history.changed", { script: "build" });
    await shell.settle();
    expect(rows().map((r) => String(shown(r).href).split("run=")[1])).toEqual(["x_3", "x_2", "x_1"]);
    const before = shell.records.length;
    shell.viewEvent("scripts.changed", {});
    await shell.settle();
    expect(shell.records).toHaveLength(before);
    expect(shell.calls.filter((c) => c.handler === "runs")).toHaveLength(4);
  });

  it("keeps the whole row in a compact two-column panel, and makes it brief in one column", async () => {
    await open(backend().handlers(), "compact");
    expect(shell.all("ui-time")).toHaveLength(1);
    shell.resize(1);
    await shell.settle();
    expect(shell.all("ui-time")).toHaveLength(0);
    expect(shell.textOf(rows()[0] as Node)).not.toContain("started by you");
    expect(shell.textOf(rows()[1] as Node)).not.toContain("exit code");
  });

  it("stops its timer of a minute when the dashboard disposes it", async () => {
    const set = vi.spyOn(globalThis, "setTimeout");
    const clear = vi.spyOn(globalThis, "clearTimeout");
    try {
      await open(backend().handlers());
      // The poller's next read, a minute after the first (READ_MS in views/panel/runs.ts).
      const timers = set.mock.calls.flatMap(([, ms], i) => (ms === 60_000 ? [set.mock.results[i]?.value as unknown] : []));
      expect(timers).toHaveLength(1);
      await close();
      expect(clear.mock.calls.map(([handle]) => handle as unknown)).toContain(timers[0]);
    } finally {
      set.mockRestore();
      clear.mockRestore();
    }
  });

  it("says there are no runs yet, with one button that opens the Runner tab", async () => {
    await open(new FakeBackend([dev]).handlers());
    expect(shell.one("ui-empty").props).toMatchObject({ title: "No runs yet", icon: "play" });
    // One action, the primary button: no second link above it.
    expect(shell.all("ui-link")).toEqual([]);
    const button = shell.byText("ui-button", "Open Runner");
    expect(button.props.tone).toBe("primary");
    await send(button, "press", null);
    expect(shell.sent("navigate")).toEqual([{ t: "navigate", route: "papote:runner" }]);
  });

  it("tells a failed read in a toast with Retry, once, and says the runs are not loaded", async () => {
    let fail: string | null = "the plugin stopped";
    const b = backend();
    const runs = b.handlers().runs as Handler;
    await open({ runs: (args) => {
      if (fail) throw new Error(fail);
      return runs(args);
    } });
    const toasts = () => shell.sent("toast").filter((m) => m.tone === "danger");
    expect(shell.all("ui-error-state")).toEqual([]);
    expect(shell.text()).toContain("Runs not loaded");
    expect(toasts()).toHaveLength(1);
    expect(toasts()[0]).toMatchObject({ text: "The runs could not be read: the plugin stopped", action: { label: "Retry" } });
    // The panel's own reads fail the same way: the toast is not raised again.
    shell.viewEvent("history.changed", { script: "dev" });
    await shell.settle();
    expect(toasts()).toHaveLength(1);
    // Retry in the panel is the person asking: the same failure is told again.
    await send(shell.byText("ui-button", "Retry"), "press", null);
    expect(toasts()).toHaveLength(2);
    fail = null;
    shell.post({ t: "toast-action", id: String(toasts()[0]?.id) });
    await shell.settle();
    expect(rows().map((r) => shown(r).state)).toEqual(["running", "failed"]);
    expect(shell.text()).not.toContain("Runs not loaded");
    // A later failure keeps the runs read before, under a toast.
    fail = "the plugin is busy";
    shell.viewEvent("history.changed", { script: "dev" });
    await shell.settle();
    expect(toasts().at(-1)).toMatchObject({ text: "The runs could not be read: the plugin is busy" });
    expect(rows().map((r) => shown(r).state)).toEqual(["running", "failed"]);
  });
});
