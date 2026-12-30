// The Memory page: the kinds stacked on one time axis, the peak, the top consumers and their
// change in plain unit tests, then the page in the tab against a stand-in shell (the legend
// hiding a kind, the consumers' links to Processes, the computer's summary, the scale to the
// alert and the alert's note).

import { afterEach, describe, expect, it, vi } from "vitest";
import { asProcesses, type History, type Point, type Proc, type Processes } from "../views/shared/answers.ts";
import { byteMax, changeOf, chartScale, consumers, shareOf, stackKinds, stackPeak, ticks, uncountedKinds } from "../views/pages/memory/model.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";
import { ALERTS, AT, backend, processesAnswer } from "./fixtures.ts";

const MB = 1024 ** 2;
const GB = 1024 ** 3;

const pt = (t: number, rss: number): Point => [t, 0, rss, 0, rss];

function proc(pid: number, name: string, rssMb: number, more: Partial<Proc> = {}): Proc {
  return { pid, parentPid: 1, depth: 1, name, kind: "other", counted: true, cpuPercent: 0, rssBytes: rssMb * MB, peakCpuPercent: 0, peakRssBytes: rssMb * MB, startedAt: AT - 10_000, owner: null, ...more };
}

const HISTORY: History = {
  range: "10m",
  total: [],
  kinds: {
    // The agent starts late: its first time is missing from it and counts 0.
    agent: [pt(AT - 200, 500), pt(AT - 100, 800)],
    server: [pt(AT - 300, 100), pt(AT - 200, 100), pt(AT - 100, 120)],
    lsp: [pt(AT - 300, 1000), pt(AT - 200, 1500), pt(AT - 100, 900)],
    terminal: [],
  },
};

describe("stacking the kinds", () => {
  it("puts every kind on the union of the times, bottom to top in the stacking order", () => {
    const s = stackKinds(HISTORY, new Set());
    expect(s.times).toEqual([AT - 300, AT - 200, AT - 100]);
    expect(s.series.map((x) => x.kind)).toEqual(["server", "agent", "lsp"]);
    expect(s.series[1]?.values).toEqual([0, 500, 800]);
    expect(s.totals).toEqual([1100, 2100, 1820]);
  });

  it("leaves out the hidden kinds and the empty ones", () => {
    const s = stackKinds(HISTORY, new Set(["lsp"]));
    expect(s.series.map((x) => x.kind)).toEqual(["server", "agent"]);
    expect(s.totals).toEqual([100, 600, 920]);
    expect(stackKinds(null, new Set())).toEqual({ times: [], series: [], totals: [], peaks: [] });
  });

  it("finds the top of the stack and its time, the first when tied, none when empty", () => {
    expect(stackPeak(stackKinds(HISTORY, new Set()))).toEqual({ time: AT - 200, value: 2100 });
    expect(stackPeak(stackKinds(HISTORY, new Set(["lsp"])))).toEqual({ time: AT - 100, value: 920 });
    expect(stackPeak({ times: [1, 2], series: [], totals: [5, 5], peaks: [5, 5] })).toEqual({ time: 1, value: 5 });
    expect(stackPeak(stackKinds(null, new Set()))).toBeNull();
  });

  it("takes the peak from the peak column, not the highest average (24 h buckets)", () => {
    const day: History = { range: "24h", total: [], kinds: { server: [[AT - 120, 0, 100, 0, 150], [AT - 60, 0, 100, 0, 110]], lsp: [[AT - 120, 0, 1000, 0, 3000], [AT - 60, 0, 1200, 0, 1300]] } };
    const s = stackKinds(day, new Set());
    expect(s.totals).toEqual([1100, 1300]);
    expect(stackPeak(s)).toEqual({ time: AT - 120, value: 3150 });
  });

  it("gives the total's own peak when it is passed, as the Overview's tile does", () => {
    const total: Point[] = [[AT - 120, 0, 1100, 0, 2900], [AT - 60, 0, 1300, 0, 1400]];
    expect(stackPeak(stackKinds(HISTORY, new Set()), total)).toEqual({ time: AT - 120, value: 2900 });
    expect(stackPeak(stackKinds(HISTORY, new Set()), [])).toEqual({ time: AT - 200, value: 2100 });
  });

  it("finds the kinds unticked in the settings from the totals", () => {
    const p = asProcesses(processesAnswer()) as Processes;
    expect(uncountedKinds(p)).toEqual(new Set());
    p.totals.byKind.lsp = { processes: 1, cpuPercent: 0, rssBytes: 1, counted: false };
    expect(uncountedKinds(p)).toEqual(new Set(["lsp"]));
    expect(uncountedKinds(null)).toEqual(new Set());
  });

  it("spaces the time axis's labels from the start to the end of the range", () => {
    expect(ticks(0, 600, 5)).toEqual([0, 150, 300, 450, 600]);
    expect(ticks(0, 600, 1)).toEqual([600]);
  });

  it("rounds the scale in the value's binary unit", () => {
    expect(byteMax(2.4 * GB)).toBe(2.5 * GB);
    expect(byteMax(700 * MB)).toBe(1000 * MB);
    expect(byteMax(0)).toBe(1);
  });
});

describe("the top consumers", () => {
  const procs = [
    proc(1, "papote-server", 182, { kind: "server" }),
    proc(2, "rust-analyzer", 1270, { kind: "lsp" }),
    proc(3, "claude", 596, { kind: "agent" }),
    proc(4, "pwsh", 40, { kind: "terminal" }),
    proc(5, "node", 60),
    proc(6, "shell-parent", 900, { context: true }),
  ];

  it("lists the largest first, never a context-only parent, with nothing left over", () => {
    const c = consumers(procs);
    expect(c.top.map((p) => p.name)).toEqual(["rust-analyzer", "claude", "papote-server", "node", "pwsh"]);
    expect(c.rest.count).toBe(0);
  });

  it("keeps at most `top` by name, the others summed under a round size", () => {
    const c = consumers(procs, 3);
    expect(c.top.map((p) => p.pid)).toEqual([2, 3, 1]);
    expect(c.rest).toEqual({ count: 2, bytes: 100 * MB, under: 100 * MB });
    expect(consumers(procs, 2).rest).toEqual({ count: 3, bytes: 282 * MB, under: 200 * MB });
    expect(consumers([]).rest.count).toBe(0);
  });

  it("gives the change from the first point of the range, new for a process started within it", () => {
    const p = proc(2, "rust-analyzer", 1270);
    expect(changeOf(p, [pt(AT - 600, 990 * MB), pt(AT, 1270 * MB)], AT - 600)).toEqual({ kind: "bytes", bytes: 280 * MB });
    expect(changeOf({ ...p, startedAt: AT - 60 }, [], AT - 600)).toEqual({ kind: "new" });
    expect(changeOf(p, undefined, AT - 600)).toBeNull();
    expect(shareOf(4 * GB, 32 * GB)).toBe(12.5);
    expect(shareOf(4 * GB, 0)).toBeNull();
  });
});

describe("the scale", () => {
  it("fits the peak, or reaches the alert's bar, and draws the bar only within the scale", () => {
    expect(chartScale(2 * GB, 8 * GB, false)).toEqual({ max: 2.5 * GB, threshold: null });
    expect(chartScale(2 * GB, 8 * GB, true)).toEqual({ max: 10 * GB, threshold: 8 * GB });
    // A peak above the bar: both scales hold it, and the line.
    expect(chartScale(9 * GB, 8 * GB, false)).toEqual({ max: 10 * GB, threshold: 8 * GB });
    expect(chartScale(2 * GB, null, true)).toEqual({ max: 2.5 * GB, threshold: null });
  });
});

let shell: FakeShell;
let running: FakeShell | null = null;

async function stop(): Promise<void> {
  if (!running) return;
  running.post({ t: "dispose" });
  await running.settle();
  running = null;
}

async function start(handlers: Record<string, Handler>): Promise<void> {
  await stop();
  shell = new FakeShell(handlers);
  running = shell;
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(["memory"], {}, "wide");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(stop);

/** The fixtures' backend with a history by kind and a process history per PID. */
function memoryBackend(asked: number[] = []): Record<string, Handler> {
  const kinds = { server: [pt(AT - 300, 180 * MB), pt(AT - 150, 181 * MB), pt(AT, 182 * MB)], lsp: [pt(AT - 300, GB), pt(AT - 150, 2 * GB), pt(AT, 1.24 * GB)] };
  return backend({
    history: (args) => {
      if (typeof args.pid === "number") {
        asked.push(args.pid);
        return { range: "10m", process: { pid: args.pid, startedAt: AT - 1000, name: "p", kind: "lsp", lastSeen: AT }, points: [pt(AT - 600, 0.9 * GB), pt(AT, 1.24 * GB)] };
      }
      return { range: String(args.range ?? "10m"), total: [], kinds };
    },
  });
}

/** The legend chip of the kind named `name`. */
const chip = (name: string) => shell.one("ui-chip", { label: name });
const chart = () => shell.all("ui-chart").find((s) => String(s.props.label).startsWith("Memory by kind")) as { props: Record<string, unknown> };

describe("the page", () => {
  it("draws the stack with its peak, a legend with each kind's total, and the consumers with their change", async () => {
    const asked: number[] = [];
    await start(memoryBackend(asked));
    const text = shell.text();
    expect(shell.one("ui-card", { title: "Memory by kind" })).toBeTruthy();
    expect(text).toMatch(/Peak 2\.18 GB · /);
    expect(chart().props).toMatchObject({ kind: "area", peak: true, format: "bytes", time: true });
    expect((chart().props.series as { name: string }[]).map((s) => s.name)).toContain("Server");
    expect(shell.textOf(chip("Server"))).toContain("182 MB");
    // The consumers: links to their row in Processes, the change of the ones listed.
    expect(shell.one("ui-link", { href: "papote:monitor/processes/17702?range=10m" })).toBeTruthy();
    expect(asked.sort()).toEqual([17702, 17800, 18244]);
    expect(text).toContain("+348 MB");
    expect(shell.textOf(chip("Agents"))).toContain("none");
    expect(text).toContain("This computer");
    expect(text).toContain("32 GB of memory");
  });

  it("keeps each consumer on one line: its name is cut, never wrapped beside what it is", async () => {
    await start(memoryBackend());
    const rows = [...shell.walk(shell.one("ui-table", { label: "The processes holding the most memory, each opening in Processes" }).id)].filter((n) => n.tag === "ui-table-row");
    expect(rows.length).toBeGreaterThan(0);
    for (const row of rows) {
      const name = [...shell.walk(row.id)].find((n) => n.tag === "ui-text");
      expect(name?.props.truncate).toBe(true);
    }
  });

  it("hides a kind when its chip is pressed, and shows it again", async () => {
    await start(memoryBackend());
    shell.event(chip("Language servers"), "press");
    await shell.settle();
    expect(chip("Language servers").props.selected).toBe(false);
    expect(shell.text()).toMatch(/Peak 182 MB · /);
    shell.event(chip("Language servers"), "press");
    await shell.settle();
    expect(chip("Language servers").props.selected).toBe(true);
    expect(shell.text()).toMatch(/Peak 2\.18 GB · /);
  });

  it("leaves a kind unticked in the settings out of the stack, its chip greyed", async () => {
    const answer = processesAnswer();
    const totals = answer.totals as { byKind: Record<string, unknown> };
    const byKind = { ...totals.byKind, lsp: { processes: 1, cpuPercent: 10, rssBytes: 1.24 * GB, counted: false } };
    await start({ ...memoryBackend(), processes: () => ({ ...answer, totals: { ...totals, byKind } }) });
    expect((chart().props.series as { name: string }[]).map((s) => s.name)).toEqual(["Server"]);
    expect(shell.text()).toMatch(/Peak 182 MB · /);
    expect(chip("Language servers").props).toMatchObject({ selected: false, disabled: true });
    expect(chip("Server").props).toMatchObject({ selected: true, disabled: false });
  });

  it("sums the small processes in one row and leaves the computer out when its memory is not known", async () => {
    const answer = processesAnswer();
    const more = [1, 2, 3, 4, 5, 6].map((i) => ({ pid: 30000 + i, parentPid: 18244, depth: 1, name: `small${String(i)}`, kind: "other", counted: true, cpuPercent: 0, rssBytes: 9 * MB, peakCpuPercent: 0, peakRssBytes: 9 * MB, startedAt: AT - 900 }));
    const procs = [...(answer.processes as unknown[]), ...more];
    await start({ ...memoryBackend(), processes: () => ({ ...answer, machine: { cpus: 16, memoryBytes: 0 }, processes: procs }) });
    // 9 processes: 7 by name, the 2 smallest summed.
    expect(shell.text()).toContain("2 more, under 10 MB each");
    expect(shell.text()).toContain("18 MB");
    expect(shell.text()).not.toContain("This computer");
  });
});

describe("the memory alert", () => {
  const scale = () => shell.one("ui-segmented", { label: "Scale" });

  it("switches the scale to the alert, with its line, and says where the bar is", async () => {
    await start(memoryBackend());
    expect(scale().props.value).toBe("fit");
    expect(scale().props.disabled).toBe(false);
    expect(chart().props.threshold ?? null).toBeNull();
    expect(shell.text()).toContain("The alert is at 8 GB (25% of 32 GB), above this scale: To the alert shows it.");
    shell.event(scale(), "change", { value: "alert" });
    await shell.settle();
    expect(scale().props.value).toBe("alert");
    expect(chart().props.threshold).toEqual(expect.any(Number));
    expect(shell.text()).toContain("scale 0 to 10 GB");
    expect(shell.text()).toContain("The dashed line is the memory alert: 8 GB (25% of 32 GB).");
  });

  it("says the alert holds, names the largest process and links to it in Processes", async () => {
    await start(memoryBackend());
    const note = shell.one("ui-panel", { label: "Memory over its alert" });
    expect(note.props.tone).toBe("warning");
    expect(shell.textOf(note)).toMatch(/Papote's processes hold 9 GB, above the alert's 8 GB, since \d{1,2}:\d\d( [AP]M)?\./);
    expect(shell.textOf(note)).toContain("The largest is rust-analyzer.exe, 6 GB.");
    expect(shell.one("ui-link", { href: "papote:monitor/processes/17702?filter=pid%3A17702&range=10m" })).toBeTruthy();
  });

  it("shows no note while the alert does not hold, and no switch while it is off", async () => {
    const off = { ...ALERTS, active: [], settings: { ...ALERTS.settings, memory: { ...ALERTS.settings.memory, on: false } } };
    await start({ ...memoryBackend(), alerts: () => off });
    expect(shell.all("ui-panel", { label: "Memory over its alert" })).toEqual([]);
    expect(scale().props.disabled).toBe(true);
    expect(shell.text()).toContain("The memory alert is off.");
    expect(chart().props.threshold ?? null).toBeNull();
  });
});
