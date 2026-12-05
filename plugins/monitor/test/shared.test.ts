// The shared modules' pure parts: formats, the chart markup, the history statistics and the
// answers' checks.

import { describe, expect, it } from "vitest";
import { alertOf, asAddresses, asAlerts, asDisk, asHistory, asProcesses, culpritTarget, CPU, PEAK_CPU } from "../views/shared/answers.ts";
import { areaChart, meter, niceMax, safeColor } from "../views/shared/chart.ts";
import { byteUnit, formats } from "../views/shared/format.ts";
import { catalogue } from "../views/shared/i18n.ts";
import { stats } from "../views/shared/series.ts";
import { ADDRESSES, ALERTS, DISK, historyAnswer, processesAnswer } from "./fixtures.ts";

const GB = 1024 ** 3;

describe("formats", () => {
  const f = formats("en-US");

  it("counts sizes in binary steps with three significant digits", () => {
    expect(byteUnit(1536)).toEqual({ unit: "kilobyte", value: 1.5 });
    expect(f.bytes(32 * GB)).toBe("32 GB");
    expect(f.bytes(1.24 * GB)).toBe("1.24 GB");
    expect(f.bytes(596 * 1024 ** 2)).toBe("596 MB");
    expect(f.bytes(0)).toBe("0 B");
    expect(f.bytes(512)).toBe("512 B");
    expect(f.bytesChange(-5)).toBe("-5 B");
    expect(f.bytesChange(0.4 * GB)).toBe("+410 MB");
    expect(f.bytesChange(-2 * GB)).toBe("-2 GB");
  });

  it("gives percents a decimal only under 10", () => {
    expect(f.percent(22.4)).toBe("22%");
    expect(f.percent(4.56)).toBe("4.6%");
    expect(f.percent(0)).toBe("0%");
  });

  it("says a duration by its largest parts", () => {
    expect(f.duration(3 * 86400 + 4 * 3600 + 12 * 60 + 5)).toBe("3 days 4 hr 12 min");
    expect(f.duration(3600 + 5)).toBe("1 hr");
    expect(f.duration(125)).toBe("2 min 5 sec");
    expect(f.duration(45)).toBe("45 sec");
    expect(f.duration(0)).toBe("0 sec");
  });

  it("falls back to English for a locale Intl does not know", () => {
    expect(formats("not a locale").locale).toBe("en");
  });
});

describe("catalogue", () => {
  const words = catalogue({ hello: "Hello {name}", "files.one": "{count} file", "files.other": "{count} files" });

  it("fills placeholders and picks plural forms in the locale", () => {
    const w = words("en");
    expect(w.t("hello", { name: "Ada" })).toBe("Hello Ada");
    expect(w.plural("files", 1)).toBe("1 file");
    expect(w.plural("files", 1200)).toBe("1,200 files");
    expect(w.t("hello")).toBe("Hello {name}");
  });
});

describe("charts", () => {
  it("rounds a scale up to 1, 2, 2.5 or 5 times a power of ten", () => {
    expect(niceMax(0)).toBe(1);
    expect(niceMax(7)).toBe(10);
    expect(niceMax(23)).toBe(25);
    expect(niceMax(3.8 * GB)).toBe(5 * 10 ** 9);
  });

  it("draws stacked areas with their lines, a threshold and a peak, and no text", () => {
    const svg = areaChart({ width: 100, height: 20, times: [0, 50, 100], from: 0, to: 100, series: [{ color: "#112233", values: [1, 2, 3] }, { color: "#445566", values: [1, 1, 1] }], max: 10, threshold: 5, peak: { time: 100, value: 4 } });
    expect(svg.startsWith('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 20" width="100" height="20">')).toBe(true);
    expect(svg.match(/<polygon/g)).toHaveLength(2);
    expect(svg.match(/<polyline/g)).toHaveLength(2);
    expect(svg).toContain("<line");
    expect(svg).toContain("<circle");
    expect(svg).not.toMatch(/<text/);
  });

  it("keeps anything but a hex colour out of the markup", () => {
    expect(safeColor("#abc")).toBe("#abc");
    expect(safeColor('red" onload="x')).toBe("#a39b8e");
    const svg = meter({ width: 100, height: 10, total: 10, segments: [{ value: 5, color: "url(http://x)" }, { value: 10, color: "#000000" }], threshold: 8 });
    expect(svg).not.toContain("url(");
    expect(svg).toContain('width="50"');
    // The second segment is cut at the bar's end.
    expect(svg.match(/width="50"/g)).toHaveLength(2);
  });

  it("draws an empty chart when there is no point", () => {
    const svg = areaChart({ width: 10, height: 10, times: [], from: 0, to: 1, series: [{ color: "#000", values: [] }], max: 1 });
    expect(svg).not.toContain("<polygon");
  });
});

describe("history statistics", () => {
  it("takes the average of a column, the peak of the peaks' column and the change", () => {
    const h = asHistory(historyAnswer());
    const s = stats(h?.total ?? [], CPU, PEAK_CPU);
    expect(s.avg).toBe(17.5);
    expect(s.peak).toEqual({ value: 27, time: 1_800_000_000 });
    expect(s.change).toBe(15);
    expect(stats([], CPU, PEAK_CPU)).toEqual({ avg: null, peak: null, change: null, last: null });
  });
});

describe("answers", () => {
  it("read the backend's answers", () => {
    const p = asProcesses(processesAnswer());
    expect(p?.processes.map((x) => x.name)).toEqual(["papote-server", "rust-analyzer", "node"]);
    expect(p?.server).toEqual({ pid: 18244, startedAt: expect.any(Number) as number, version: "0.9.0" });
    const disk = asDisk(DISK);
    expect(disk && disk.measuring !== true ? disk.volume?.free : null).toBe(61.3 * GB);
    expect(asDisk({ measuredAt: null, measuring: true })).toEqual({ measuring: true, measuredAt: null });
    expect(asAddresses(ADDRESSES)?.lan?.address).toBe("192.168.1.23");
    expect(asAddresses({ lan: null, publicIp: { state: "off" } })).toEqual({ lan: null, publicIp: { state: "off" } });
  });

  it("read another shape as null, and drop a malformed process row", () => {
    expect(asProcesses({})).toBeNull();
    expect(asHistory([])).toBeNull();
    expect(asDisk({ measuredAt: "now" })).toBeNull();
    expect(asAddresses({ publicIp: { state: "maybe" } })).toBeNull();
    const answer = processesAnswer();
    (answer.processes as unknown[]).push({ pid: "x" }, { pid: 1, name: "a", kind: "gpu", rssBytes: 1, cpuPercent: 1 });
    expect(asProcesses(answer)?.processes).toHaveLength(3);
  });
});

describe("the alerts answer", () => {
  it("reads the thresholds, the alerts that hold and the events", () => {
    const a = asAlerts(ALERTS);
    expect(a?.settings.memory).toEqual({ on: true, percent: 25, minutes: 1, bytes: 8 * GB });
    expect(a?.settings.disk.bytes).toBe(20 * GB);
    expect(a?.settings.process.on).toBe(false);
    expect(a?.events.map((e) => e.state)).toEqual(["started", "cleared", "started"]);
    const memory = alertOf(a, "memory");
    expect(memory?.culprit?.pid).toBe(17702);
    expect(alertOf(a, "cpu")).toBeNull();
    expect(memory && culpritTarget(memory)).toEqual({ page: "processes", path: ["17702"], query: { filter: "pid:17702" } });
  });

  it("drops a malformed alert, keeps a disk alert without culprit, and refuses another shape", () => {
    const a = asAlerts({ ...ALERTS, active: [{ id: "nope" }, { id: "disk", since: 1, value: 1, bar: 2, culprit: null }], events: "x" });
    expect(a?.active).toHaveLength(1);
    expect(a?.active[0]?.culprit).toBeNull();
    expect(a?.active[0] && culpritTarget(a.active[0])).toBeNull();
    expect(a?.events).toEqual([]);
    expect(asAlerts({ active: [] })).toBeNull();
    expect(asAlerts(null)).toBeNull();
    expect(asAlerts({ ...ALERTS, settings: { ...ALERTS.settings, memory: { on: true } } })).toBeNull();
  });
});
