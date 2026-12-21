// @vitest-environment jsdom
// The meters and status family: the readers of their props (a bar's parts and mark, a time's
// spec), the words and the next tick of a `ui-time`, the tree's checks of their nodes against the
// contract, and the drawing (a threshold mark, a state's tone and icon, a time that ticks).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { STATE_TONE, STATUS_STATES } from "@papote/plugin";
import { contrast, MIN_CONTRAST, parseColor, type Rgb } from "../src/log/contrast";
import { ViewTree } from "../src/plugins/tree";
import base from "../src/styles/base.css?raw";
import dark from "../src/styles/theme.css?raw";
import { Progress } from "../src/ui/lib/display";
import { TONE_FILL } from "../src/ui/lib/look";
import { Gauge, Meter, Status, StatusDot, Time } from "../src/ui/lib/meters/Meters";
import { barOf, fractionOf, segmentsOf, stateOf } from "../src/ui/lib/meters/meterModel";
import { durationText, nextTickMs, relativeText, timeSpecOf, timeText, type TimeSpec } from "../src/ui/lib/meters/timeModel";

const spec = (over: Partial<TimeSpec>): TimeSpec => ({ at: 0, mode: "relative", until: null, done: "", precision: "second", ...over });

/** The body of the first block that `opener` starts in a stylesheet. */
const block = (css: string, opener: string): string => {
  const start = css.indexOf(opener);
  expect(start).toBeGreaterThanOrEqual(0);
  return css.slice(start + opener.length, css.indexOf("}", start));
};

/** A colour token's value in a block (`--ok-text: #1d6b33`). */
const tokenOf = (body: string, name: string): Rgb => {
  const value = new RegExp(`(?:^|[\\s;])${name}:\\s*([^;\\n]+)`).exec(body)?.[1] ?? "";
  const rgb = parseColor(value);
  expect(rgb, name).not.toBeNull();
  return rgb ?? [0, 0, 0];
};

describe("a bar's model", () => {
  it("is the value out of the max, kept within it, with a mark where the threshold is", () => {
    expect(barOf({ value: 30, max: 60, threshold: 45 })).toEqual({ progress: { value: 30, max: 60 }, segments: null, mark: 75 });
    expect(barOf({ value: 500, max: 60 }).progress).toEqual({ value: 60, max: 60 });
  });

  it("draws no mark for a threshold outside the bar or not a number, and is unknown without a value", () => {
    expect([barOf({ value: 1, threshold: 101 }).mark, barOf({ value: 1, threshold: -1 }).mark, barOf({ value: 1, threshold: "80" }).mark]).toEqual([null, null, null]);
    expect(barOf({}).progress).toBeNull();
  });

  it("takes segments in order, cut at the max, ignoring what is no positive number", () => {
    const parts = segmentsOf([{ value: 30, tone: "success", label: "Used" }, { value: "x" }, { value: -4 }, { value: 90, tone: "danger" }, { value: 5 }], 100);
    expect(parts).toEqual([
      { percent: 30, tone: "success", label: "Used" },
      { percent: 70, tone: "danger", label: "" },
    ]);
    const bar = barOf({ segments: [{ value: 25 }, { value: 25 }], max: 100, value: 99 });
    expect(bar.progress).toEqual({ value: 50, max: 100 });
    expect(bar.segments).toHaveLength(2);
  });

  it("keeps at most twelve segments", () => {
    expect(segmentsOf(Array.from({ length: 30 }, () => ({ value: 1 })), 100)).toHaveLength(12);
  });

  it("gives a gauge its fraction, 0 when unknown", () => {
    expect(fractionOf(barOf({ value: 1, max: 4 }))).toBe(0.25);
    expect(fractionOf(barOf({}))).toBe(0);
  });

  it("reads a state only from the vocabulary", () => {
    expect([stateOf("failed"), stateOf("exploded"), stateOf(3)]).toEqual(["failed", null, null]);
  });
});

describe("a time's words", () => {
  it("says how long ago, or until, in the unit that fits", () => {
    // The narrow style's spelling (`4s ago` or `4 sec. ago`) depends on the ICU data: the number and the direction do not.
    expect(relativeText(-4000, "en")).toMatch(/^4\s?s.* ago$/);
    expect(relativeText(-125_000, "en")).toMatch(/^2\s?m.* ago$/);
    expect(relativeText(7_300_000, "en")).toMatch(/^in 2\s?h/);
    expect(relativeText(-100, "en")).toBe("now");
  });

  it("writes a length as its two largest units", () => {
    expect(durationText(3_845_000, "second", "en")).toBe("1h 4m");
    expect(durationText(125_000, "second", "en")).toBe("2m 5s");
    expect(durationText(5_900, "second", "en")).toBe("5s");
    expect(durationText(125_000, "minute", "en")).toBe("2m");
    expect(durationText(20_000, "minute", "en")).toBe("0m");
  });

  it("counts a duration up to now or to its end, and a countdown down to zero then to `done`", () => {
    expect(timeText(spec({ mode: "duration", at: 1000 }), 6000, "en")).toBe("5s");
    expect(timeText(spec({ mode: "duration", at: 1000, until: 3000 }), 99_000, "en")).toBe("2s");
    expect(timeText(spec({ mode: "countdown", at: 10_500 }), 10_000, "en")).toBe("1s");
    expect(timeText(spec({ mode: "countdown", at: 10_000 }), 12_000, "en")).toBe("0s");
    expect(timeText(spec({ mode: "countdown", at: 10_000, done: "Now" }), 12_000, "en")).toBe("Now");
  });
});

describe("when a time next changes", () => {
  it("waits for the next whole second of a count, the next minute past a minute, never under 250 ms or over a minute", () => {
    expect(nextTickMs(spec({ mode: "duration", at: 0 }), 1400)).toBe(600);
    expect(nextTickMs(spec({ mode: "duration", at: 0 }), 1900)).toBe(250);
    expect(nextTickMs(spec({ mode: "relative", at: 0 }), 4300)).toBe(700);
    expect(nextTickMs(spec({ mode: "relative", at: 0 }), 150_000)).toBe(30_000);
    expect(nextTickMs(spec({ mode: "relative", at: 0 }), 3 * 3600_000 + 1)).toBe(60_000);
    expect(nextTickMs(spec({ mode: "countdown", at: 10_500 }), 10_000)).toBe(501);
  });

  it("stops for a duration with an end and a countdown that is over", () => {
    expect(nextTickMs(spec({ mode: "duration", at: 0, until: 5 }), 10)).toBeNull();
    expect(nextTickMs(spec({ mode: "countdown", at: 5 }), 10)).toBeNull();
  });

  it("reads its props: no moment, no time", () => {
    expect(timeSpecOf({ at: "soon" })).toBeNull();
    expect(timeSpecOf({ at: 1e300 })).toBeNull();
    expect(timeSpecOf({ at: 5, mode: "duration", until: 9, precision: "minute" })).toEqual({ at: 5, mode: "duration", until: 9, done: "", precision: "minute" });
    expect(timeSpecOf({ at: 5, mode: "weekly", until: 9 })).toMatchObject({ mode: "relative", until: null });
  });
});

describe("the contract", () => {
  const node = (tag: string, props: Record<string, unknown>) => ({ op: "insert", parent: "~", index: 0, node: { id: "n", kind: "element", tag, props, events: [], children: [] } });

  it("takes each node with its props and refuses another prop", () => {
    for (const [tag, props] of [
      ["ui-meter", { label: "CPU", value: 3, threshold: 2, segments: [], text: "3", size: "small" }],
      ["ui-gauge", { label: "Disk", value: 3, showLabel: true, size: "large" }],
      ["ui-status-dot", { label: "Running", state: "running" }],
      ["ui-status", { state: "failed", detail: "exit 1", icon: "x" }],
      ["ui-time", { at: 1, mode: "countdown", until: 2, done: "Now", precision: "minute" }],
      ["ui-progress", { label: "Memory", value: 1, threshold: 2, segments: [], valueText: "1 of 2" }],
    ] as const) {
      expect(new ViewTree().apply([node(tag, props)])).toEqual([]);
    }
    expect(new ViewTree().apply([node("ui-time", { at: 1, format: "long" })])[0]).toMatchObject({ code: "bad-prop" });
  });
});

describe("the drawing", () => {
  let dispose: (() => void) | undefined;
  let clock = 0;
  beforeEach(() => { vi.useFakeTimers(); clock = 1_000_000; });
  afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; vi.useRealTimers(); });
  const mount = (view: () => ReturnType<typeof Meter>) => { dispose = render(view, document.body); };

  it("draws a bar's threshold mark and its segments", () => {
    mount(() => createComponent(Progress, { label: "Memory", progress: { value: 5, max: 10 }, mark: 80, segments: [{ percent: 30, tone: "success", label: "A" }, { percent: 20, tone: "danger", label: "B" }] }));
    const bar = document.querySelector("[role=progressbar]");
    expect(bar?.querySelectorAll("i")).toHaveLength(2);
    expect(bar?.querySelector(".ui-bar-mark")).not.toBeNull();
    expect(bar?.getAttribute("aria-valuenow")).toBe("5");
  });

  it("draws a meter's label and reading, and a gauge as a named meter", () => {
    mount(() => createComponent(Meter, { label: "CPU", bar: barOf({ value: 40 }), text: "40%" }));
    expect(document.body.textContent).toContain("CPU");
    expect(document.body.textContent).toContain("40%");
    dispose?.();
    mount(() => createComponent(Gauge, { label: "Disk", bar: barOf({ value: 30, threshold: 80 }), text: "30%", showLabel: true }));
    const gauge = document.querySelector("meter");
    expect(gauge?.getAttribute("aria-label")).toBe("Disk");
    expect(gauge?.getAttribute("value")).toBe("30");
    expect(document.querySelector("line")).not.toBeNull();
  });

  it("draws a state as a badge with the state's tone and icon, and as a named dot", () => {
    mount(() => createComponent(Status, { state: "failed", detail: "exit 1" }));
    const badge = document.querySelector("strong");
    expect(badge?.getAttribute("data-tone")).toBe("danger");
    expect(badge?.textContent).toContain("Failed");
    expect(badge?.textContent).toContain("exit 1");
    dispose?.();
    mount(() => createComponent(StatusDot, { label: "Up", state: "running" }));
    const dot = document.querySelector("[data-state=running]");
    expect(dot?.textContent).toBe("Up");
    expect(dot?.getAttribute("title")).toBe("Up");
    expect(dot?.getAttribute("data-tone")).toBe("primary");
  });

  it("draws a badge's detail in the badge's own colour, at 4.5:1 on its fill in both themes, for every state", () => {
    const themes = [block(base, ":root {"), block(dark, ':root[data-theme="dark"] {')];
    for (const state of STATUS_STATES) {
      mount(() => createComponent(Status, { state, detail: "200" }));
      const badge = document.querySelector("strong");
      const detail = [...(badge?.querySelectorAll("span") ?? [])].find((s) => s.textContent.trim() === "200");
      // Its normal weight sets it apart; an opacity or a colour of its own would leave the badge's tested pair.
      expect(detail?.className, state).toContain("font-normal");
      expect(detail?.className, state).not.toMatch(/(^|\s)(opacity|text)-/);
      const tone = STATE_TONE[state];
      expect(badge?.getAttribute("data-tone")).toBe(tone);
      const [ground, ink] = TONE_FILL[tone].split(" ").map((c) => c.replace(/^(bg|text)-/, "--"));
      for (const theme of themes) {
        expect(contrast(tokenOf(theme, ink ?? ""), tokenOf(theme, ground ?? "")), `${state} ${ink} on ${ground}`).toBeGreaterThanOrEqual(MIN_CONTRAST);
      }
      dispose?.();
      dispose = undefined;
    }
  });

  it("ticks a time by itself, and stops at the end of a duration", () => {
    mount(() => createComponent(Time, { spec: spec({ mode: "duration", at: clock }), locale: "en", now: () => clock }));
    expect(document.querySelector("time")?.textContent).toBe("0s");
    clock += 3000;
    vi.advanceTimersByTime(3000);
    expect(document.querySelector("time")?.textContent).toBe("3s");
    dispose?.();
    mount(() => createComponent(Time, { spec: spec({ mode: "countdown", at: clock + 2000, done: "Now" }), locale: "en", now: () => clock }));
    expect(document.querySelector("time")?.textContent).toBe("2s");
    clock += 2500;
    vi.advanceTimersByTime(2500);
    expect(document.querySelector("time")?.textContent).toBe("Now");
    expect(vi.getTimerCount()).toBe(0);
  });
});
