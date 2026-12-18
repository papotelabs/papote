// Monitor's one-subject Dashboard panels (views/panels/{cpu,memory,disk,alerts}.ts) in a stand-in
// Dashboard: what each shows and reads, its tone while its alert holds, and its notice line.

import { afterEach, describe, expect, it, vi } from "vitest";
import { asAlerts, type Alerts } from "../views/shared/answers.ts";
import { pageLink } from "../views/shared/page.ts";
import { alertHref } from "../views/panels/health/model.ts";
import { ALERTS, AT, backend, processesAnswer } from "./fixtures.ts";
import { called, startPanel, stopPanel } from "./panelShell.ts";

const GiB = 1024 ** 3;
const CULPRIT = pageLink("processes", ["17702"], { filter: "pid:17702" });
const MEMORY = ALERTS.active[0];
const CPU_ALERT = { id: "cpu", since: AT, overSince: AT - 60, value: 91, bar: 80, notified: true, culprit: { pid: 5, startedAt: AT - 600, name: "cargo", kind: "terminal", cpuPercent: 64.4, rssBytes: 0 } };
const DISK_ALERT = { id: "disk", since: AT, overSince: AT, value: 12 * GiB, bar: 20 * GiB, notified: true, culprit: null };

/** `alerts` answering with `active`. */
const holding = (...active: unknown[]) => () => ({ ...ALERTS, active });
const calm = holding();

afterEach(async () => {
  await stopPanel();
  vi.restoreAllMocks();
});

describe("the cpu panel", () => {
  it("shows Papote's CPU now and its sparkline, and reads only the usage and the alerts", async () => {
    const shell = await startPanel("cpu", backend({ alerts: calm }));
    const text = shell.text();
    for (const s of ["CPU", "22%", "of 16 cores"]) expect(text).toContain(s);
    expect(shell.byText("ui-link", "CPU").props.href).toBe(pageLink("overview", [], {}));
    expect(shell.all("ui-chart").map((c) => c.props.kind)).toEqual(["sparkline"]);
    expect(shell.all("ui-progress")).toEqual([]);
    expect(shell.all("ui-callout")).toEqual([]);
    expect(text).not.toContain("Open Monitor");
    expect(text).not.toContain("top:");
    expect(called(shell)).toEqual(["alerts", "history", "processes"]);
    expect(shell.calls.find((c) => c.handler === "history")?.args).toEqual({ range: "10m", watch: false });
  });

  it("takes an hour and names the busiest process from two columns", async () => {
    const shell = await startPanel("cpu", backend({ alerts: calm }), { columns: 2, config: {} });
    expect(shell.calls.find((c) => c.handler === "history")?.args).toEqual({ range: "1h", watch: false });
    expect(shell.text()).toContain("top: rust-analyzer");
  });

  it("turns amber with the alert's bar while the CPU alert holds, and leads to its culprit", async () => {
    const shell = await startPanel("cpu", backend({ alerts: holding(CPU_ALERT) }));
    const alert = (asAlerts({ ...ALERTS, active: [CPU_ALERT] }) as Alerts).active[0];
    if (!alert) throw new Error("no alert");
    const link = shell.byText("ui-link", "CPU");
    expect(link.props).toMatchObject({ tone: "warning", href: alertHref(alert) });
    expect(shell.one("ui-chart").props).toMatchObject({ threshold: 80 });
    expect((shell.one("ui-chart").props.series as { color: string }[])[0]?.color).toBe("warning");
    // The memory alert is not the CPU panel's.
    const calmCpu = await startPanel("cpu", backend());
    expect(calmCpu.byText("ui-link", "CPU").props.tone).toBeUndefined();
  });
});

describe("the memory panel", () => {
  it("shows the memory Papote holds and its share of the computer's", async () => {
    const shell = await startPanel("memory", backend({ alerts: calm }), { columns: 2, config: {} });
    const text = shell.text();
    for (const s of ["Memory", "3.8 GB", "12% of 32 GB", "top: rust-analyzer"]) expect(text).toContain(s);
    expect(shell.byText("ui-link", "Memory").props.href).toBe(pageLink("memory", [], {}));
    expect(called(shell)).toEqual(["alerts", "history", "processes"]);
  });

  it("turns amber while the memory alert holds, its name opening the culprit, with no alert line", async () => {
    const shell = await startPanel("memory", backend());
    expect(shell.byText("ui-link", "Memory").props).toMatchObject({ tone: "warning", href: CULPRIT });
    expect(shell.one("ui-chart").props).toMatchObject({ threshold: 8 * GiB });
    expect(shell.all("ui-callout")).toEqual([]);
  });

  it("waits for the backend's first sample", async () => {
    const unsampled = () => ({ ...processesAnswer(), sampledAt: null, totals: { processes: 0, cpuPercent: 0, rssBytes: 0 } });
    const shell = await startPanel("memory", backend({ alerts: calm, processes: unsampled }));
    expect(shell.text()).not.toContain("0 B");
    expect(shell.text()).toContain("Memory …");
  });
});

describe("the disk panel", () => {
  it("shows the drive's free space, the data folder's size and how full the drive is, reading only the disk and the alerts", async () => {
    const shell = await startPanel("disk", backend({ alerts: calm }));
    const text = shell.text();
    for (const s of ["Disk", "61.3 GB free", "data 4.2 GB"]) expect(text).toContain(s);
    expect(shell.one("ui-progress").props).toMatchObject({ value: 476 * GiB - 61.3 * GiB, max: 476 * GiB });
    expect(shell.byText("ui-link", "Disk").props.href).toBe(pageLink("disk", [], {}));
    expect(shell.all("ui-chart")).toEqual([]);
    expect(called(shell)).toEqual(["alerts", "disk"]);
  });

  it("turns its bar amber while the disk alert holds", async () => {
    const shell = await startPanel("disk", backend({ alerts: holding(DISK_ALERT) }));
    expect(shell.one("ui-progress").props.tone).toBe("warning");
    expect(shell.byText("ui-link", "Disk").props.tone).toBe("warning");
  });

  it("says why it cannot read the disk", async () => {
    const shell = await startPanel("disk", backend({ alerts: calm, disk: () => { throw new Error("disk gone"); } }));
    expect(shell.text()).toContain("Could not read Monitor: disk gone");
    expect(shell.one("ui-text", { tone: "danger" })).toBeDefined();
  });
});

describe("the alerts panel", () => {
  it("lists every alert that holds, each with its Show it, and the link to Monitor", async () => {
    const shell = await startPanel("alerts", backend({ alerts: holding(MEMORY, CPU_ALERT) }));
    const boxes = shell.all("ui-callout", { tone: "warning" });
    expect(boxes.map((b) => shell.textOf(b))).toEqual([
      "Memory over 25% for 3 min · rust-analyzer.exe 6 GB. Show it",
      "CPU over 80% for 2 min · cargo 64%. Show it",
    ]);
    const shows = shell.all("ui-link").filter((l) => shell.textOf(l) === "Show it");
    expect(shows.map((l) => l.props.href)[0]).toBe(CULPRIT);
    expect(shows).toHaveLength(2);
    expect(shell.byText("ui-link", "Open Monitor").props.href).toBe(pageLink("overview", [], {}));
    expect(shell.text()).not.toContain("All normal");
    expect(called(shell)).toEqual(["alerts", "processes"]);
    expect(shell.calls.some((c) => c.handler === "history" || c.handler === "disk")).toBe(false);
  });

  it("says all is normal, with the processes, when no alert holds", async () => {
    const shell = await startPanel("alerts", backend({ alerts: calm }));
    expect(shell.all("ui-callout")).toEqual([]);
    expect(shell.text()).toContain("All normal · 3 processes");
    expect(shell.byText("ui-link", "Open Monitor")).toBeDefined();
  });

  it("says why it cannot read the alerts", async () => {
    const shell = await startPanel("alerts", backend({ alerts: () => { throw new Error("backend stopped"); } }));
    expect(shell.text()).toContain("Could not read Monitor: backend stopped");
  });
});
