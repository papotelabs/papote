// The Papote's health panel (views/panels/health.ts): its model in plain unit tests (the context
// read as untrusted, the links, the alert line, the footer), its polling against fake timers, then
// the panel in a stand-in shell, normal and during an alert.

import { afterEach, describe, expect, it, vi } from "vitest";
import { FakeShell as CommonFakeShell } from "@papote/plugin-common/testing";
import { asAlerts, asProcesses, type Alerts } from "../views/shared/answers.ts";
import { formats } from "../views/shared/format.ts";
import { pageLink } from "../views/shared/page.ts";
import { alertLine, footer, rangeFor, readContext, rowAlert, rowHref, topConsumer } from "../views/panels/health/model.ts";
import { DISK_MS, FIRST_SAMPLE_MS, PanelPoller, USAGE_MS, panelEvery, sourcesFor } from "../views/panels/health/poll.ts";
import { healthWords } from "../views/panels/health/strings.ts";
import type { Handler } from "./fakeShell.ts";
import { ALERTS, AT, backend, processesAnswer } from "./fixtures.ts";

const GiB = 1024 ** 3;
const w = healthWords("en");
const f = formats("en");
const alerts = asAlerts(ALERTS) as Alerts;
const calm = asAlerts({ ...ALERTS, active: [] }) as Alerts;
const CULPRIT = pageLink("processes", ["17702"], { filter: "pid:17702" });

describe("reading the context", () => {
  it("keeps the rows it knows, in its own order, and all three when none is left", () => {
    expect(readContext({ columns: 2, config: { rows: ["disk", "cpu", "cpu", "gpu", 3] } })).toEqual({ columns: 2, rows: ["cpu", "disk"] });
    expect(readContext({ columns: 1, config: { rows: [] } }).rows).toEqual(["cpu", "memory", "disk"]);
    expect(readContext({ config: "rows" }).rows).toEqual(["cpu", "memory", "disk"]);
    expect(readContext({ config: { rows: "cpu" } }).rows).toEqual(["cpu", "memory", "disk"]);
  });

  it("reads a bad width as one column, and gives the sparklines an hour from two", () => {
    for (const columns of [0, 5, 1.5, "2", null]) expect(readContext({ columns }).columns).toBe(1);
    expect(rangeFor(1)).toBe("10m");
    expect(rangeFor(2)).toBe("1h");
  });
});

describe("where the rows lead", () => {
  it("opens each row's page while all is normal", () => {
    expect(rowHref("cpu", calm)).toBe(pageLink("overview", [], {}));
    expect(rowHref("memory", calm)).toBe(pageLink("memory", [], {}));
    expect(rowHref("disk", null)).toBe(pageLink("disk", [], {}));
  });

  it("opens the culprit from the row its alert marks", () => {
    expect(rowAlert(alerts, "memory")?.id).toBe("memory");
    expect(rowAlert(alerts, "cpu")).toBeNull();
    expect(rowHref("memory", alerts)).toBe(CULPRIT);
    expect(rowHref("cpu", alerts)).toBe(pageLink("overview", [], {}));
    const proc = asAlerts({ ...ALERTS, active: [{ ...ALERTS.active[0], id: "process" }] }) as Alerts;
    expect(rowAlert(proc, "memory")?.id).toBe("process");
  });
});

describe("the alert line", () => {
  const now = AT + 60;

  it("names the alert, how long it has held and the culprit, with a link to it", () => {
    const first = alerts.active[0];
    if (!first) throw new Error("no alert");
    expect(alertLine(first, alerts, f, w, now)).toEqual({ lead: "Memory over 25%", rest: "for 3 min · rust-analyzer.exe 6 GB.", href: CULPRIT });
  });

  it("says the CPU's share and the disk's free space; the disk alert leads to Disk", () => {
    const cpu = asAlerts({ ...ALERTS, active: [{ id: "cpu", since: AT, overSince: AT - 60, value: 91, bar: 80, notified: true, culprit: { pid: 5, name: "cargo", kind: "terminal", cpuPercent: 64.4, rssBytes: 0 } }] }) as Alerts;
    const c = cpu.active[0];
    if (!c) throw new Error("no alert");
    expect(alertLine(c, cpu, f, w, now)).toMatchObject({ lead: "CPU over 80%", rest: "for 2 min · cargo 64%." });
    const disk = asAlerts({ ...ALERTS, active: [{ id: "disk", since: AT, overSince: AT, value: 12 * GiB, bar: 20 * GiB, notified: true, culprit: null }] }) as Alerts;
    const d = disk.active[0];
    if (!d) throw new Error("no alert");
    expect(alertLine(d, disk, f, w, now)).toEqual({ lead: "Disk under 20 GB free", rest: "for 1 min · 12 GB free.", href: pageLink("disk", [], {}) });
  });

  it("says all is normal in the footer, with the processes once sampled", () => {
    const p = asProcesses(processesAnswer());
    expect(footer(p, w)).toBe("All normal · 3 processes");
    expect(footer(null, w)).toBe("All normal");
  });

  it("finds the top consumer among the counted processes", () => {
    const p = asProcesses(processesAnswer());
    expect(topConsumer(p, "memory")?.name).toBe("rust-analyzer");
    expect(topConsumer(null, "cpu")).toBeNull();
  });
});

describe("polling", () => {
  it("reads only what the shown rows need, the usage every minute", () => {
    expect(sourcesFor(["disk"])).toEqual(["disk", "alerts"]);
    expect(sourcesFor(["cpu"])).toEqual(["processes", "history", "alerts"]);
    const state = { range: "10m" as const, processes: null, history: null, disk: null, alerts: null, errors: {} };
    expect(panelEvery("processes", state)).toBe(USAGE_MS);
    expect(panelEvery("history", { ...state, processes: { sampledAt: null } as never })).toBe(FIRST_SAMPLE_MS);
    expect(panelEvery("alerts", state)).toBe(10_000);
    expect(panelEvery("disk", state)).toBe(5_000);
    expect(panelEvery("disk", { ...state, disk: { measuredAt: 1 } as never })).toBe(DISK_MS);
  });

  it("reads the usage again at once when an alert starts, and nothing while paused", async () => {
    const calls: string[] = [];
    const timers: { fn: () => void; ms: number }[] = [];
    let answer: unknown = { ...ALERTS, active: [] };
    const poller = new PanelPoller({
      call: (h) => { calls.push(h); return Promise.resolve(h === "alerts" ? answer : h === "processes" ? processesAnswer() : { total: [] }); },
      setTimer: (fn, ms) => timers.push({ fn, ms }),
      clearTimer: () => undefined,
    }, "10m", () => undefined);
    const turn = () => new Promise((r) => setTimeout(r, 0));
    poller.want(["processes", "history", "alerts"]);
    await turn();
    expect([...calls].sort()).toEqual(["alerts", "history", "processes"]);
    expect(timers.map((t) => t.ms).sort()).toEqual([10_000, USAGE_MS, USAGE_MS]);
    // Ten seconds on, `alerts` answers with an alert: the usage is read now, not in a minute.
    calls.length = 0;
    answer = ALERTS;
    timers.find((t) => t.ms === 10_000)?.fn();
    await turn();
    expect([...calls].sort()).toEqual(["alerts", "history", "processes"]);
    // Hidden: a timer that still fires reads nothing.
    calls.length = 0;
    poller.pause();
    for (const t of timers.splice(0)) t.fn();
    await turn();
    expect(calls).toEqual([]);
    poller.resume();
    await turn();
    expect([...calls].sort()).toEqual(["alerts", "history", "processes"]);
    poller.dispose();
  });
});

class PanelShell extends CommonFakeShell {
  initPanel(context: Record<string, unknown>, size = "regular"): void {
    this.initView("dashboard.panel", { instance: "p_1", dashboard: "d_1", rows: "3", ...context }, size);
  }
}

let shell: PanelShell;
let running: PanelShell | null = null;

async function stop(): Promise<void> {
  if (!running) return;
  running.post({ t: "dispose" });
  await running.settle();
  running = null;
}

async function start(context: Record<string, unknown> = { columns: 1, config: {} }, handlers: Record<string, Handler> = backend({ alerts: () => ({ ...ALERTS, active: [] }) })): Promise<void> {
  await stop();
  vi.spyOn(Date, "now").mockReturnValue((AT + 60) * 1000);
  shell = new PanelShell(handlers);
  running = shell;
  shell.install();
  vi.resetModules();
  await import("../views/panels/health.ts");
  shell.initPanel(context);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(async () => {
  await stop();
  vi.restoreAllMocks();
});

describe("the panel", () => {
  it("shows CPU, memory and the data folder's drive, each a link to its page", async () => {
    await start();
    const text = shell.text();
    for (const s of ["22%", "of 16 cores", "3.8 GB", "12% of 32 GB", "61.3 GB free", "data 4.2 GB", "All normal · 3 processes"]) expect(text).toContain(s);
    expect(shell.byText("ui-link", "CPU").props.href).toBe(pageLink("overview", [], {}));
    expect(shell.byText("ui-link", "Memory").props.href).toBe(pageLink("memory", [], {}));
    expect(shell.byText("ui-link", "Disk").props.href).toBe(pageLink("disk", [], {}));
    expect(shell.byText("ui-link", "Open Monitor").props.href).toBe(pageLink("overview", [], {}));
    expect(shell.all("ui-panel")).toEqual([]);
    expect(shell.all("ui-chart").map((c) => c.props.kind)).toEqual(["sparkline", "sparkline"]);
    expect(shell.one("ui-progress").props).toMatchObject({ value: 476 * GiB - 61.3 * GiB, max: 476 * GiB, label: "The data folder's drive: 61.3 GB free of 476 GB" });
    expect(text).not.toContain("top:");
  });

  it("reads the usage over 10 minutes, never `addresses`, and without the top consumer in one column", async () => {
    await start();
    expect(shell.calls.find((c) => c.handler === "history")?.args).toEqual({ range: "10m", watch: false });
    expect(shell.calls.some((c) => c.handler === "addresses")).toBe(false);
  });

  it("takes an hour and names the top consumer from two columns", async () => {
    await start({ columns: 2, config: {} });
    expect(shell.calls.find((c) => c.handler === "history")?.args).toEqual({ range: "1h", watch: false });
    expect(shell.text()).toContain("top: rust-analyzer");
  });

  it("sets its rows further apart than a row's own lines from two columns, close in one", async () => {
    // The panel's root stack: its rows are its children, each a stack of its own lines.
    const root = () => shell.nodes.get(shell.nodes.get("~")?.children[0] ?? "");
    await start({ columns: 2, config: {} });
    const wide = root();
    const row = shell.nodes.get(wide?.children.find((c) => shell.textOf(shell.nodes.get(c) as never).startsWith("CPU")) ?? "");
    expect(row?.props.gap).toBe(0);
    expect(wide?.props.gap).toBe(3);
    await start({ columns: 1, config: {} });
    expect(root()?.props.gap).toBe(1);
  });

  it("never lets the backend count its usage reads as a view watching", async () => {
    await start({ columns: 2, config: {} });
    const usage = shell.calls.filter((c) => c.handler === "processes" || c.handler === "history");
    expect(usage.length).toBeGreaterThanOrEqual(2);
    expect(usage.every((c) => c.args.watch === false)).toBe(true);
  });

  it("shows only the rows its config keeps, and reads only what they need", async () => {
    await start({ columns: 1, config: { rows: ["disk"] } });
    expect(shell.all("ui-link").map((l) => shell.textOf(l))).toEqual(["Disk", "Open Monitor"]);
    expect(shell.calls.some((c) => c.handler === "processes" || c.handler === "history")).toBe(false);
  });

  it("puts the alert line on top in the warning tone, its Show it and the memory row opening the culprit", async () => {
    await start({ columns: 1, config: {} }, backend());
    const box = shell.one("ui-callout", { tone: "warning" });
    expect(shell.textOf(box)).toBe("Memory over 25% for 3 min · rust-analyzer.exe 6 GB. Show it");
    expect(shell.byText("ui-link", "Show it").props.href).toBe(CULPRIT);
    const memory = shell.byText("ui-link", "Memory");
    expect(memory.props.href).toBe(CULPRIT);
    expect(memory.props.tone).toBe("warning");
    expect(shell.byText("ui-link", "CPU").props.tone).toBeUndefined();
    // The footer gives way to the alert line: the three rows have no room for both.
    expect(shell.text()).not.toContain("All normal");
  });

  it("waits for the backend's first sample rather than showing zeros", async () => {
    await start({ columns: 1 }, backend({ processes: () => ({ ...processesAnswer(), sampledAt: null, totals: { processes: 0, cpuPercent: 0, rssBytes: 0 } }), alerts: () => ({ ...ALERTS, active: [] }) }));
    const text = shell.text();
    expect(text).not.toContain("0 B");
    expect(text).toContain("CPU …");
    expect(text).toContain("All normal");
    expect(text).not.toContain("0 processes");
  });

  it("says why it cannot read Monitor", async () => {
    await start({ columns: 1 }, backend({ alerts: () => { throw new Error("backend stopped"); } }));
    expect(shell.text()).toContain("Could not read Monitor: backend stopped");
  });
});
