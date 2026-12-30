// The chart family (ui/lib/charts): the checks of a view's props, the formats, the geometry of the
// marks and the hit test, the legend's entries, the theme tokens, and the tree's rules for
// `ui-chart` and `ui-legend`.

import { describe, expect, it } from "vitest";
import { barRects, donutArcs, frameOf, heatCells, hitTest, levelOf, seriesPaths, valuePos, xPos, xTicks } from "../src/ui/lib/charts/chartGeometry";
import { chartColorOf, chartOf, formatValue, legendEntriesOf as legendItemsOf, peakOf, summaryOf, tipOf } from "../src/ui/lib/charts/chartModel";
import { paintOf } from "../src/ui/lib/charts/chartPaint";
import { themeTokens } from "../src/ui/plugins/themeTokens";
import { ViewTree } from "../src/plugins/tree";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = []) => ({
  id, kind: "element", tag, props, events: [], children,
});
const insert = (node: unknown) => ({ op: "insert", parent: "~", index: 0, node });
const id = (v: number) => String(v);

describe("chartOf", () => {
  it("reads an area chart: stacked by default, one value per entry of x, a nice top above the stack", () => {
    const m = chartOf({
      kind: "area", label: "CPU", x: [0, 10, 20],
      series: [{ name: "A", values: [1, 2, 3] }, { name: "B", values: [1, 1, 1] }],
      threshold: 4, peak: true,
    });
    expect(m).toMatchObject({ kind: "area", stacked: true, points: 3, from: 0, to: 20, min: 0, threshold: 4, peak: true });
    expect(m.max).toBeGreaterThanOrEqual(4);
    expect(m.ticks[0]).toBe(0);
    expect(m.series.map((s) => s.color)).toEqual([0, 1]);
  });

  it("keeps a max and a min the view gave, and a height inside the limits", () => {
    expect(chartOf({ kind: "line", series: [{ values: [1, 2] }], max: 100, min: 10, height: 99999 })).toMatchObject({ min: 10, max: 100, height: 480 });
    expect(chartOf({ kind: "line", height: 1 }).height).toBe(6);
    expect(chartOf({ kind: "sparkline" }).height).toBe(32);
  });

  it("is hostile-proof: wrong types, huge lists, odd colours and control characters", () => {
    const m = chartOf({
      kind: "not-a-kind", label: 5, series: [null, "x", { name: "bad\u0000name", values: [1, "2", Infinity, NaN, null], color: "url(x)" }, { values: "no" }],
      x: "nope", categories: [1, "a"], threshold: "high", format: "hex", unit: "x".repeat(100), height: "tall", levels: 99,
    });
    expect(m.kind).toBe("line");
    expect(m.series).toHaveLength(2);
    expect(m.series[0]?.name).toBe("bad name");
    expect(m.series[0]?.values).toEqual([1, 0, 0, 0, null]);
    expect(m.series[0]?.color).toBe(0);
    expect(m.threshold).toBeUndefined();
    expect(m.format).toBe("number");
    expect(m.unit).toHaveLength(12);
    expect(m.levels).toBe(10);
    const many = chartOf({ kind: "line", series: Array.from({ length: 50 }, () => ({ values: Array.from({ length: 6000 }, () => 1) })) });
    expect(many.series).toHaveLength(12);
    expect(many.points).toBe(5000);
  });

  it("makes a donut of one value per series, and a heatmap of a bounded grid", () => {
    const d = chartOf({ kind: "donut", series: [{ name: "a", values: [3, 9] }, { name: "b", values: [1] }] });
    expect(d.series.map((s) => s.values)).toEqual([[3], [1]]);
    expect(d.max).toBeGreaterThanOrEqual(4);
    const h = chartOf({ kind: "heatmap", grid: [[0, 1, 4], [2, 0]], rows: ["a", "b"], categories: ["x", "y", "z"], levels: 4 });
    expect(h).toMatchObject({ levels: 4, max: 4 });
    expect(chartOf({ kind: "heatmap", grid: Array.from({ length: 300 }, () => Array.from({ length: 300 }, () => 1)) }).grid.flat().length).toBeLessThanOrEqual(40000);
  });

  it("turns legend, axis and tooltip off where they mean nothing", () => {
    expect(chartOf({ kind: "sparkline", axis: true, legend: true })).toMatchObject({ axis: false, legend: false, tooltip: false });
    expect(chartOf({ kind: "donut", axis: true, legend: true })).toMatchObject({ axis: false, legend: true });
    expect(chartOf({ kind: "line", axis: true, tooltip: false })).toMatchObject({ axis: true, tooltip: false });
  });

  it("reads a colour as a palette index or a tone and nothing else", () => {
    expect([chartColorOf(2), chartColorOf(-3), chartColorOf("danger"), chartColorOf("red"), chartColorOf(null)]).toEqual([2, 3, "danger", undefined, undefined]);
  });
});

describe("formatValue", () => {
  it("writes bytes in binary units to three digits, percents and numbers with their unit", () => {
    // As every size is written (formats().bytes): KB, MB, GB of 1024, never KiB.
    expect(formatValue(0, "bytes", "", "en")).toMatch(/^0\sB$/);
    expect(formatValue(1536, "bytes", "", "en")).toMatch(/^1\.5\sKB$/);
    expect(formatValue(2.33 * 1024 ** 3, "bytes", "", "en")).toMatch(/^2\.33\sGB$/);
    expect(formatValue(123 * 1024 ** 2, "bytes", "", "en")).toMatch(/^123\sMB$/);
    expect(formatValue(-1536, "bytes", "", "en")).toMatch(/^-1\.5\sKB$/);
    expect(formatValue(42.4, "percent", "", "en")).toBe("42%");
    expect(formatValue(4.25, "percent", "", "en")).toBe("4.3%");
    expect(formatValue(12.5, "number", "ms", "en")).toBe("12.5 ms");
    expect(formatValue(Number.NaN, "number", "", "en")).toBe("0");
  });
});

describe("the tooltip and the peak", () => {
  it("says each series' value at a point, with its colour", () => {
    const m = chartOf({ kind: "line", label: "x", x: [5, 6], series: [{ name: "A", values: [1, 2], color: "danger" }], unit: "ms" });
    expect(tipOf(m, 1, "en")).toEqual({ title: "6", rows: [{ name: "A", value: "2 ms", color: "danger" }] });
    expect(tipOf(m, 9, "en")).toBeNull();
  });

  it("says a bar's category, a slice's share and a cell's row and column", () => {
    const b = chartOf({ kind: "bar", categories: ["Mon", "Tue"], series: [{ name: "A", values: [1, 2] }] });
    expect(tipOf(b, 1, "en")?.title).toBe("Tue");
    const d = chartOf({ kind: "donut", series: [{ name: "a", values: [1] }, { name: "b", values: [3] }] });
    expect(tipOf(d, 1, "en")?.rows[0]?.value).toBe("3 (75%)");
    const h = chartOf({ kind: "heatmap", grid: [[1, 2], [3, 4]], rows: ["r1", "r2"], categories: ["c1", "c2"] });
    expect(tipOf(h, 3, "en")).toMatchObject({ title: "r2 · c2" });
  });

  it("finds the highest point of the stack, or of any series when not stacked", () => {
    const stacked = chartOf({ kind: "area", series: [{ values: [1, 5, 1] }, { values: [1, 1, 1] }] });
    expect(peakOf(stacked)).toEqual({ index: 1, value: 6, series: 1 });
    const line = chartOf({ kind: "line", series: [{ values: [1, 2, 1] }, { values: [0, 1, 9] }] });
    expect(peakOf(line)).toEqual({ index: 2, value: 9, series: 1 });
    expect(peakOf(chartOf({ kind: "line" }))).toBeNull();
  });

  it("gives the label as the accessible name", () => {
    expect(summaryOf(chartOf({ kind: "line", label: "CPU" }), "en")).toBe("CPU");
  });
});

describe("the geometry", () => {
  const area = chartOf({ kind: "area", x: [0, 1, 2], series: [{ values: [1, 1, 1] }, { values: [1, 2, 3] }], max: 8, height: 100 });
  const f = frameOf(area, 200, (v) => String(v));

  it("keeps the plot inside the box and scales values and x", () => {
    expect(f.left + f.pw + f.right).toBeCloseTo(200);
    expect(f.top + f.ph + f.bottom).toBeCloseTo(100);
    expect(valuePos(area, f, 0)).toBeCloseTo(f.top + f.ph);
    expect(valuePos(area, f, 8)).toBeCloseTo(f.top);
    expect(valuePos(area, f, 800)).toBeCloseTo(f.top);
    expect(xPos(area, f, 0)).toBeCloseTo(f.left);
    expect(xPos(area, f, 2)).toBeCloseTo(f.left + f.pw);
  });

  it("stacks series: the second's top is at the sum", () => {
    const [first, second] = seriesPaths(area, f);
    expect(first?.tops[2]?.y).toBeCloseTo(valuePos(area, f, 1));
    expect(second?.tops[2]?.y).toBeCloseTo(valuePos(area, f, 4));
    expect(second?.area.endsWith("Z")).toBe(true);
  });

  it("finds the nearest point under the pointer, and none outside the plot", () => {
    expect(hitTest(area, f, xPos(area, f, 1) + 3, 50)).toBe(1);
    expect(hitTest(area, f, 0, 50)).toBeNull();
    expect(hitTest(chartOf({ kind: "line" }), f, 10, 10)).toBeNull();
  });

  it("makes grouped and stacked bars, upright and lying", () => {
    const grouped = chartOf({ kind: "bar", categories: ["a", "b"], series: [{ values: [2, 4] }, { values: [4, 2] }], max: 4, height: 100, axis: false });
    const gf = frameOf(grouped, 100, (v) => String(v));
    const rects = barRects(grouped, gf);
    expect(rects).toHaveLength(4);
    expect(rects.find((r) => r.series === 0 && r.category === 1)?.h).toBeCloseTo(gf.ph);
    const stacked = chartOf({ kind: "bar", stacked: true, categories: ["a"], series: [{ values: [1] }, { values: [3] }], max: 4, height: 100 });
    const sf = frameOf(stacked, 100, (v) => String(v));
    const [one, two] = barRects(stacked, sf);
    expect(one && two && one.y).toBeGreaterThan(two?.y ?? 0);
    expect((one?.h ?? 0) + (two?.h ?? 0)).toBeCloseTo(sf.ph);
    // A meter: one stacked bar along the whole width, no margin.
    const meter = chartOf({ kind: "bar", horizontal: true, stacked: true, categories: ["d"], series: [{ values: [30] }, { values: [20] }], max: 100, height: 10 });
    const mf = frameOf(meter, 200, (v) => String(v));
    expect(mf).toMatchObject({ left: 0, right: 0, top: 0, bottom: 0, pw: 200, ph: 10 });
    const bars = barRects(meter, mf);
    expect(bars[0]).toMatchObject({ x: 0 });
    expect(bars[0]?.w).toBeCloseTo(60);
    expect(bars[1]?.x).toBeCloseTo(60);
    expect(bars[1]?.w).toBeCloseTo(40);
    expect(hitTest(meter, mf, 50, 5)).toBe(0);
  });

  it("makes donut arcs that cover the circle, and finds the slice under a point", () => {
    const d = chartOf({ kind: "donut", series: [{ name: "a", values: [1] }, { name: "b", values: [1] }, { name: "z", values: [0] }], height: 100 });
    const arcs = donutArcs(d, 100);
    expect(arcs.map((a) => a.series)).toEqual([0, 1]);
    expect(arcs[0]?.to).toBeCloseTo(Math.PI);
    const df = frameOf(d, 100, (v) => String(v));
    expect(hitTest(d, df, 50 + 40, 50)).toBe(0);
    expect(hitTest(d, df, 50 - 40, 50)).toBe(1);
    expect(hitTest(d, df, 50, 50)).toBeNull();
    const whole = chartOf({ kind: "donut", series: [{ values: [5] }], height: 100 });
    expect(donutArcs(whole, 100)).toHaveLength(1);
    expect(donutArcs(chartOf({ kind: "donut", series: [{ values: [0] }] }), 100)).toEqual([]);
  });

  it("shades heat cells in steps and hits the cell under the pointer", () => {
    expect([levelOf(0, 10, 5), levelOf(1, 10, 5), levelOf(10, 10, 5), levelOf(99, 10, 5), levelOf(5, 0, 5)]).toEqual([0, 1, 5, 5, 0]);
    const h = chartOf({ kind: "heatmap", grid: [[0, 5], [10, 1]], levels: 5, height: 40 });
    const hf = frameOf(h, 40, (v) => String(v));
    const cells = heatCells(h, hf);
    expect(cells.map((c) => c.level)).toEqual([0, 3, 5, 1]);
    expect(hitTest(h, hf, 35, 30)).toBe(3);
  });

  it("labels the x axis from `from` to `to`, and thins crowded category labels", () => {
    const ticks = xTicks(area, f, (v) => `t${String(v)}`);
    expect(ticks[0]).toMatchObject({ label: "t0", anchor: "start" });
    expect(ticks.at(-1)).toMatchObject({ anchor: "end" });
    const crowded = chartOf({ kind: "bar", categories: Array.from({ length: 40 }, (_, i) => `Cat ${id(i)}`), series: [{ values: Array.from({ length: 40 }, () => 1) }], axis: true });
    const cf = frameOf(crowded, 200, (v) => String(v));
    expect(xTicks(crowded, cf, id).length).toBeLessThan(20);
  });
});

describe("colours, the legend and the tokens", () => {
  it("paints a palette index by theme and a tone by a token of the page", () => {
    expect(paintOf(0, "light")).not.toBe(paintOf(0, "dark"));
    expect(paintOf(8, "light")).toBe(paintOf(0, "light"));
    expect(paintOf("danger", "dark")).toMatch(/^var\(--/);
  });

  it("reads a legend's items: a label is required, colours default to the palette in order", () => {
    expect(legendItemsOf([{ label: "A" }, { value: "x" }, null, { label: "B", color: "danger", value: "2 GB" }, "str"])).toEqual([
      { label: "A", color: 0 },
      { label: "B", color: "danger", value: "2 GB" },
    ]);
    expect(legendItemsOf("no")).toEqual([]);
  });

  it("sends the chart palette and the page's colours as tokens", () => {
    const tokens = themeTokens("dark");
    expect(tokens["chart1"]).toMatch(/^#/);
    expect(tokens["chart8"]).toBeDefined();
    expect(Object.values(tokens).every((v) => typeof v === "string")).toBe(true);
  });
});

describe("the tree's rules for the chart components", () => {
  it("takes a chart and a legend with their props, and refuses children and unknown props", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("c", "ui-chart", { kind: "line", label: "x", series: [{ values: [1] }], axis: true }))])).toEqual([]);
    expect(tree.apply([insert(el("l", "ui-legend", { label: "k", items: [{ label: "A" }] }))])).toEqual([]);
    expect(tree.apply([insert(el("c2", "ui-chart", { kind: "line", colour: "red" }))])[0]).toMatchObject({ code: "bad-prop" });
    expect(tree.apply([insert(el("c3", "ui-chart", { kind: "line" }, [{ id: "t", kind: "text", data: "hi" }]))])[0]).toMatchObject({ code: "bad-node" });
  });
});
