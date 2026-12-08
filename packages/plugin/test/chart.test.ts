// The chart family of the contract (packages/plugin/src/chart.ts): the entries in COMPONENTS, the
// types a view's nodes take, the scale and the palette.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { CHART_PALETTE, CHART_PALETTE_SIZE, chartColor, niceMax, niceScale, type ChartSeries } from "../src/chart";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the chart components", () => {
  it("has ui-chart and ui-legend, drawn from props alone", () => {
    expect(COMPONENTS["ui-chart"].props).toContain("series");
    expect(COMPONENTS["ui-chart"].props).toContain("threshold");
    expect(COMPONENTS["ui-chart"]).toMatchObject({ events: [], children: false });
    expect(COMPONENTS["ui-legend"]).toEqual({ props: ["label", "items", "vertical"], events: [], children: false });
    const v = createView(port);
    const chart = v.el("ui-chart", {
      kind: "area",
      label: "CPU",
      series: [{ name: "Server", values: [1, 2, 3], color: 0 }, { name: "Agent", values: [1, 1, 1], color: "warning" }],
      x: [0, 50, 100],
      time: true,
      threshold: 80,
      peak: true,
      axis: true,
      legend: true,
      format: "percent",
    });
    const legend = v.el("ui-legend", { label: "Kinds", items: [{ label: "Server", color: 0, value: "2 GB" }] });
    expect([chart, legend].map((n) => n.tag)).toEqual(["ui-chart", "ui-legend"]);
    expectTypeOf<ComponentProps["ui-chart"]["kind"]>().toEqualTypeOf<"line" | "area" | "bar" | "sparkline" | "donut" | "heatmap">();
    expectTypeOf<keyof ComponentEvents["ui-chart"]>().toEqualTypeOf<never>();
  });

  it("takes null in a series' values as a missing sample", () => {
    expectTypeOf<ChartSeries["values"]>().toEqualTypeOf<(number | null)[]>();
    const chart = createView(port).el("ui-chart", { kind: "line", label: "CPU", series: [{ values: [1, null, 3] }], x: [0, 10, 20] });
    expect(chart.props.series).toEqual([{ values: [1, null, 3] }]);
  });
});

describe("niceScale", () => {
  it("rounds to steps of 1, 2 or 5 and includes both ends in the ticks", () => {
    expect(niceScale(0, 97)).toMatchObject({ min: 0, max: 100, step: 20 });
    expect(niceScale(0, 97).ticks).toEqual([0, 20, 40, 60, 80, 100]);
    expect(niceScale(0, 1, 5).ticks).toEqual([0, 0.2, 0.4, 0.6, 0.8, 1]);
    expect(niceScale(3, 7).min).toBeLessThanOrEqual(3);
    expect(niceScale(3, 7).max).toBeGreaterThanOrEqual(7);
  });

  it("copes with an empty range, a reversed one and numbers that are not", () => {
    expect(niceScale(0, 0)).toMatchObject({ min: 0, max: 1 });
    expect(niceScale(5, 5).min).toBe(0);
    expect(niceScale(-5, -5).max).toBe(0);
    expect(niceScale(10, 0).max).toBe(10);
    const odd = niceScale(Number.NaN, Number.POSITIVE_INFINITY);
    expect(odd.ticks.length).toBeGreaterThan(1);
  });
});

describe("niceMax", () => {
  it("is the first of 1, 2, 2.5, 5 × 10ⁿ at or above the value", () => {
    expect(niceMax(0)).toBe(1);
    expect(niceMax(Number.NaN)).toBe(1);
    expect(niceMax(7)).toBe(10);
    expect(niceMax(23)).toBe(25);
    expect(niceMax(3.8e9)).toBe(5e9);
  });
});

describe("the palette", () => {
  it("has eight colours for each theme and wraps an index", () => {
    expect(CHART_PALETTE.light).toHaveLength(CHART_PALETTE_SIZE);
    expect(CHART_PALETTE.dark).toHaveLength(CHART_PALETTE_SIZE);
    expect(chartColor("light", 0)).toBe(CHART_PALETTE.light[0]);
    expect(chartColor("dark", 9)).toBe(CHART_PALETTE.dark[1]);
    expect(chartColor("light", -1)).toBe(CHART_PALETTE.light[7]);
    expect(chartColor("light", Number.NaN)).toBe(CHART_PALETTE.light[0]);
  });
});
