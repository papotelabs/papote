// The shared modules' pure parts: formats, the chart props, the history statistics and the
// answers' checks.

import { describe, expect, it } from "vitest";
import { alertOf, asAddresses, asAlerts, asDisk, asHistory, asProcesses, culpritTarget, CPU, PEAK_CPU, type Point } from "../views/shared/answers.ts";
import { meterProps, niceMax } from "../views/shared/chart.ts";
import { DISK_COLOR, KIND_COLOR } from "../views/shared/palette.ts";
import { ROW_TEXT_MAX, byteUnit, clip, formats } from "../views/shared/format.ts";
import { catalogue } from "../views/shared/i18n.ts";
import { sharedWords } from "../views/shared/strings.ts";
import { gapped, stats } from "../views/shared/series.ts";
import { ADDRESSES, ALERTS, DISK, historyAnswer, processesAnswer } from "./fixtures.ts";

const GB = 1024 ** 3;

describe("formats", () => {
  const f = formats("en-US");

  it("counts sizes in binary steps with three significant digits, a no-break space before the unit", () => {
    expect(byteUnit(1536)).toEqual({ unit: "kilobyte", value: 1.5 });
    // Never a plain space: a line would end between "85.1" and "MB".
    const sizes = [f.bytes(32 * GB), f.bytes(1.24 * GB), f.bytes(596 * 1024 ** 2), f.bytes(0), f.bytes(512), f.bytesChange(-5), f.bytesChange(0.4 * GB), f.bytesChange(-2 * GB)];
    expect(sizes).toEqual(["32\u00A0GB", "1.24\u00A0GB", "596\u00A0MB", "0\u00A0B", "512\u00A0B", "-5\u00A0B", "+410\u00A0MB", "-2\u00A0GB"]);
  });

  it("cuts a row's secondary text to one line's worth, with an ellipsis", () => {
    expect(clip("Terminal · pwsh in shell")).toBe("Terminal · pwsh in shell");
    const cut = clip("Fix the runner's restart race on Windows");
    expect(cut).toBe("Fix the runner's restart ra…");
    expect(Array.from(cut)).toHaveLength(ROW_TEXT_MAX);
  });

  it("cuts between graphemes, never a letter from its accent nor an emoji from its parts", () => {
    const accent = "e\u0301";
    // The accented letter is the last one kept: a cut between code points would drop its accent.
    expect(clip(`abc${accent}fgh`, 5)).toBe(`abc${accent}…`);
    // Five graphemes in six code points fit in five.
    expect(clip(`abc${accent}d`, 5)).toBe(`abc${accent}d`);
    const thumb = "\u{1F44D}\u{1F3FD}";
    expect(clip(`abc${thumb}defg`, 5)).toBe(`abc${thumb}…`);
    const family = "\u{1F469}\u200D\u{1F469}\u200D\u{1F467}";
    expect(clip(`ab${family}cdef`, 4)).toBe(`ab${family}…`);
    expect(clip(`ab${family}c`, 4)).toBe(`ab${family}c`);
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

describe("the tab's words", () => {
  it("keeps the header's badge within the 12 characters the shell draws of it", () => {
    const w = sharedWords("en");
    for (const key of ["up", "notSampled"] as const) expect(Array.from(w.t(key)).length).toBeLessThanOrEqual(12);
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

  it("makes a meter: segments stacked along one bar out of the total, with a tick for the threshold", () => {
    const props = meterProps("The drive", 10, [{ name: "Data", value: 5, color: 0 }, { name: "Free", value: -1, color: 7 }], 28, 8);
    expect(props).toMatchObject({ kind: "bar", horizontal: true, stacked: true, max: 10, min: 0, height: 28, threshold: 8, thresholdTone: "warning" });
    expect(props.series?.map((s) => s.values)).toEqual([[5], [0]]);
    expect(meterProps("x", 0, [], 10).max).toBe(1);
    expect(meterProps("x", 10, [], 10)).not.toHaveProperty("threshold");
  });

  it("gives each kind and each disk category a place in the palette", () => {
    expect(Object.values(KIND_COLOR).every((c) => typeof c === "number" && c >= 0 && c < 8)).toBe(true);
    expect(Object.values(DISK_COLOR).every((c) => typeof c === "number" && c >= 0 && c < 8)).toBe(true);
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

describe("a column as a chart series", () => {
  const point = (t: number, cpu: number): Point => [t, cpu, 0, cpu, 0];

  it("sends the values and the times as they are when the samples keep their pace", () => {
    const points = [0, 10, 20, 30].map((t, i) => point(t, i));
    expect(gapped(points, CPU)).toEqual({ x: [0, 10, 20, 30], values: [0, 1, 2, 3] });
    expect(gapped([], CPU)).toEqual({ x: [], values: [] });
    expect(gapped([point(5, 7)], CPU)).toEqual({ x: [5], values: [7] });
  });

  it("puts a null, not a 0, after the last sample before a pause (the computer slept)", () => {
    const points = [point(0, 1), point(10, 2), point(20, 3), point(2000, 4), point(2010, 5)];
    expect(gapped(points, CPU)).toEqual({ x: [0, 10, 20, 30, 2000, 2010], values: [1, 2, 3, null, 4, 5] });
  });

  it("leaves a late sample or two of a busy moment alone", () => {
    const points = [point(0, 1), point(10, 2), point(20, 3), point(45, 4), point(55, 5)];
    expect(gapped(points, CPU).values).toEqual([1, 2, 3, 4, 5]);
  });

  it("judges a pause by the pace of the range: a minute of buckets tolerates a few minutes", () => {
    const points = [point(0, 1), point(60, 2), point(120, 3), point(300, 4), point(1200, 5)];
    expect(gapped(points, CPU).values).toEqual([1, 2, 3, 4, null, 5]);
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
