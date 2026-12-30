// The Overview's alert states: the events listed newest first with how long each held, then the
// page in the tab, with the fixture's memory alert holding and with none.

import { afterEach, describe, expect, it, vi } from "vitest";
import type { AlertEvent } from "../views/shared/answers.ts";
import { eventRows } from "../views/pages/alerts/model.ts";
import { formats } from "../views/shared/format.ts";
import { FakeShell, type Handler, type Node } from "./fakeShell.ts";
import "./loadTab.ts";
import { ALERTS, AT, backend } from "./fixtures.ts";

describe("the events", () => {
  it("lists them newest first, a clearing with how long it held since its start", () => {
    const events: AlertEvent[] = [
      { id: "memory", state: "cleared", at: AT - 9000 },
      { id: "cpu", state: "started", at: AT - 7200 },
      { id: "cpu", state: "cleared", at: AT - 6960 },
      { id: "memory", state: "started", at: AT - 60 },
    ];
    expect(eventRows(events)).toEqual([
      { id: "memory", state: "started", at: AT - 60, held: null },
      { id: "cpu", state: "cleared", at: AT - 6960, held: 240 },
      { id: "cpu", state: "started", at: AT - 7200, held: null },
      // Its start is older than the day kept: how long it held is not known.
      { id: "memory", state: "cleared", at: AT - 9000, held: null },
    ]);
    expect(eventRows([])).toEqual([]);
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
  shell.init([], {}, "wide");
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(stop);

/** A tile's panel by its title. */
const tile = (title: string): Node => shell.one("ui-card", { title });
/** The state badge of a tile: the badge in its panel reading normal or alert. */
const badge = (title: string): Node => {
  const ids = new Set([...shell.walk(tile(title).id)].map((n) => n.id));
  return shell.find("ui-badge", (b) => ids.has(b.id));
};
const cpuChart = () => shell.find("ui-chart", (s) => String(s.props.label).startsWith("Papote's CPU"));
const events = () => shell.one("ui-card", { title: "Events" });

const NORMAL = { ...ALERTS, active: [], events: [] };
const OFF = {
  ...NORMAL,
  settings: {
    ...ALERTS.settings,
    memory: { ...ALERTS.settings.memory, on: false },
    cpu: { ...ALERTS.settings.cpu, on: false },
    disk: { ...ALERTS.settings.disk, on: false },
  },
};

describe("the Overview's top processes", () => {
  it("keeps each row on one line: the name is cut, never wrapped beside what it runs", async () => {
    await start(backend());
    const rows = [...shell.walk(shell.one("ui-table", { label: "The processes holding the most memory" }).id)].filter((n) => n.tag === "ui-table-row");
    expect(rows.length).toBeGreaterThan(0);
    for (const row of rows) {
      const texts = [...shell.walk(row.id)].filter((n) => n.tag === "ui-text");
      expect(texts.every((t) => t.props.truncate === true)).toBe(true);
    }
  });
});

describe("the Overview's alerts", () => {
  it("puts the tile whose alert holds in alert, says each bar, draws the CPU line and lists the events", async () => {
    await start(backend());
    expect(shell.textOf(badge("Memory"))).toBe("alert");
    expect(badge("Memory").props.tone).toBe("warning");
    expect(shell.textOf(badge("CPU"))).toBe("normal");
    expect(badge("Disk").props.tone).toBe("success");
    expect(shell.textOf(tile("CPU"))).toContain("alert above 80% for 2 min");
    expect(shell.textOf(tile("Memory"))).toContain("alert at 25% (8 GB)");
    expect(shell.textOf(tile("Disk"))).toContain("alert under 20 GB");
    expect(cpuChart().props.threshold).toBe(80);
    const ev = shell.textOf(events());
    expect(ev).toContain("Memory above 25% for 1 min");
    expect(ev).toContain("cleared CPU above 80% held 4 min");
    expect(ev).toContain("CPU above 80% for 2 min");
    // Newest first.
    expect(ev.indexOf("Memory above")).toBeLessThan(ev.indexOf("cleared"));
    expect(shell.all("ui-badge", { tone: "warning" }).map((b) => shell.textOf(b))).toEqual(expect.arrayContaining(["alert"]));
  });

  it("dates an event of another day, so yesterday's 14:02 does not read as today's", async () => {
    const yesterday = AT - 20 * 3600;
    await start(backend({ alerts: () => ({ ...NORMAL, events: [{ id: "cpu", state: "started", at: yesterday }] }) }));
    const f = formats("en");
    const when = f.when(yesterday, AT);
    expect(when).not.toBe(f.time(yesterday));
    expect(shell.textOf(events())).toContain(when);
  });

  it("keeps every tile normal with no alert, and says the day had none", async () => {
    await start(backend({ alerts: () => NORMAL }));
    for (const t of ["CPU", "Memory", "Disk"]) {
      expect(shell.textOf(badge(t))).toBe("normal");
      expect(badge(t).props.tone).toBe("success");
    }
    expect(shell.textOf(events())).toContain("No alert in the last 24 hours.");
    expect(cpuChart().props.threshold).toBe(80);
  });

  it("says alert off and draws no line when the alerts are off", async () => {
    await start(backend({ alerts: () => OFF }));
    expect(shell.textOf(tile("CPU"))).toContain("alert off");
    expect(shell.textOf(tile("Memory"))).toContain("alert off");
    expect(shell.textOf(tile("Disk"))).toContain("alert off");
    expect(cpuChart().props.threshold ?? null).toBeNull();
  });
});
