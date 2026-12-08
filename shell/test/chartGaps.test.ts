// @vitest-environment jsdom
// A chart's missing samples (ui/lib/charts): a series' `null` (a monitor asleep) breaks its line and
// its area there, with no point drawn at it and never a straight line across; the axes are taken from
// the samples there are; a sample alone between two gaps shows as a dot; the tooltip says "no sample".

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { Chart } from "../src/ui/lib/charts/Chart";
import { barRects, frameOf, seriesPaths, valuePos } from "../src/ui/lib/charts/chartGeometry";
import { chartOf, peakOf, tipOf } from "../src/ui/lib/charts/chartModel";

/** The subpaths of an SVG path: one per `M`. */
const strokes = (d: string | null | undefined): string[] => (d ?? "").split("M").filter((s) => s !== "");

describe("a missing sample, read", () => {
  it("stays null, and the axes come from the samples there are", () => {
    const m = chartOf({ kind: "line", series: [{ values: [-4, null, 6, "x"] }] });
    expect(m.series[0]?.values).toEqual([-4, null, 6, 0]);
    expect(m.min).toBeLessThanOrEqual(-4);
    expect(m.max).toBeGreaterThanOrEqual(6);
    expect(m.max).toBeLessThan(20);
    // Only nulls: the axis is the empty one, not a range made of zeros taken for samples.
    const none = chartOf({ kind: "line", series: [{ values: [null, null] }] });
    expect(none).toMatchObject({ min: 0, max: 1 });
  });

  it("is never the peak, and the tooltip says it has no sample", () => {
    const m = chartOf({ kind: "line", series: [{ name: "CPU", values: [2, null, 1] }] });
    expect(peakOf(m)).toMatchObject({ index: 0, value: 2 });
    expect(tipOf(m, 1, "en")?.rows[0]?.value).toBe("no sample");
  });

  it("draws no bar, and a stacked series above a gap rests on what is below it", () => {
    const stacked = chartOf({ kind: "area", x: [0, 1, 2], series: [{ values: [1, null, 1] }, { values: [2, 2, 2] }] });
    const frame = frameOf(stacked, 300, String);
    const [low, high] = seriesPaths(stacked, frame);
    expect(low?.tops[1]).toBeNull();
    expect(strokes(low?.line)).toHaveLength(2);
    // The upper series is whole: at the gap it rests on 0, so its top there is 2, not 3.
    expect(high?.tops.every((p) => p !== null)).toBe(true);
    expect(strokes(high?.line)).toHaveLength(1);
    expect(high?.tops[1]?.y).toBe(valuePos(stacked, frame, 2));
    expect(high?.tops[0]?.y).toBe(valuePos(stacked, frame, 3));
    const bars = chartOf({ kind: "bar", categories: ["a", "b"], series: [{ values: [null, 2] }] });
    expect(bars.series[0]?.values).toEqual([null, 2]);
    expect(barRects(bars, frameOf(bars, 300, String)).map((r) => r.category)).toEqual([1]);
  });
});

describe("a line with a gap, drawn", () => {
  let dispose: (() => void) | undefined;
  afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

  function draw(props: Record<string, unknown>) {
    const host = document.createElement("div");
    document.body.append(host);
    const model = chartOf(props);
    dispose = render(() => createComponent(Chart, { model }), host);
    const box = host.querySelector<HTMLElement>("[tabindex]");
    if (!box) throw new Error("no focusable chart");
    return { host, box, model };
  }

  it("breaks the line at the null in the middle, with no point there", () => {
    const { host, box } = draw({ kind: "line", label: "CPU", x: [0, 1, 2, 3, 4], series: [{ name: "CPU", values: [1, 3, null, 2, 4] }] });
    const line = host.querySelector('path[fill="none"]');
    const parts = strokes(line?.getAttribute("d"));
    // Two strokes, of two points each: 0–1 and 3–4; nothing joins 1 to 3 across the gap.
    expect(parts).toHaveLength(2);
    expect(parts.map((p) => p.split("L").length)).toEqual([2, 2]);
    expect(host.querySelectorAll("[data-chart-dot]")).toHaveLength(0);

    // The keys walk onto the gap: the tooltip says so, and no hover point is drawn for it.
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true, cancelable: true }));
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    expect(host.querySelector("[data-chart-tip]")?.textContent).toContain("no sample");
    expect(host.querySelectorAll('circle[r="3"]')).toHaveLength(0);
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowRight", bubbles: true, cancelable: true }));
    expect(host.querySelectorAll('circle[r="3"]')).toHaveLength(1);
  });

  it("shows a sample alone between two gaps as a dot, and an area as one shape per run", () => {
    const { host } = draw({ kind: "area", stacked: false, x: [0, 1, 2, 3, 4], series: [{ values: [1, 2, null, 5, null] }] });
    expect(host.querySelectorAll("[data-chart-dot]")).toHaveLength(1);
    const area = host.querySelector('path[stroke="none"]');
    expect((area?.getAttribute("d") ?? "").match(/Z/g)).toHaveLength(2);
  });
});
