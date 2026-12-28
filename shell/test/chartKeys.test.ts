// @vitest-environment jsdom
// A chart's keys and words (ui/lib/charts): on a heatmap whose rows differ in length the arrows land
// only on cells that exist and reach the last one; the tooltip stands beside the point in
// right-to-left too (the plot is not mirrored); a line, area or bar chart's accessible name says
// its points and its highest value, not only its label.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it } from "vitest";
import { Chart } from "../src/ui/lib/charts/Chart";
import { keyTarget, stopCount } from "../src/ui/lib/charts/chartKeys";
import { chartOf, summaryOf, tipOf } from "../src/ui/lib/charts/chartModel";

// Row 0 holds one cell, row 1 three: indexes are row * 3 + column, so 1 and 2 are holes.
const ragged = chartOf({ kind: "heatmap", grid: [[1], [2, 3, 4]], rows: ["r1", "r2"], categories: ["c1", "c2", "c3"] });

describe("the keys over a ragged heatmap", () => {
  it("count the cells that exist", () => {
    expect(stopCount(ragged)).toBe(4);
  });

  it("reach the first and the last cell, and land only on cells", () => {
    expect(keyTarget(ragged, -1, "Home")).toBe(0);
    expect(keyTarget(ragged, -1, "End")).toBe(5);
    expect(tipOf(ragged, 5, "en")?.rows[0]?.value).toBe("4");
    // → from the end of row 0 goes on to the start of row 1, ← back.
    expect(keyTarget(ragged, 0, "ArrowRight")).toBe(3);
    expect(keyTarget(ragged, 3, "ArrowLeft")).toBe(0);
    // ↓ keeps the column; ↑ to a shorter row takes its last cell.
    expect(keyTarget(ragged, 0, "ArrowDown")).toBe(3);
    expect(keyTarget(ragged, 5, "ArrowUp")).toBe(0);
    // At the edges a key stays put.
    expect(keyTarget(ragged, 5, "ArrowRight")).toBe(5);
    expect(keyTarget(ragged, 5, "ArrowDown")).toBe(5);
    for (const k of ["Home", "End", "ArrowRight", "ArrowLeft", "ArrowDown", "ArrowUp"]) {
      for (const from of [-1, 0, 3, 4, 5]) {
        const to = keyTarget(ragged, from, k);
        expect(typeof to === "number" ? tipOf(ragged, to, "en") : null).not.toBeNull();
      }
    }
  });

  it("skip a row with no cell", () => {
    const holed = chartOf({ kind: "heatmap", grid: [[1, 2], [], [3, 4]] });
    expect(keyTarget(holed, 1, "ArrowDown")).toBe(5);
    expect(keyTarget(holed, 1, "ArrowRight")).toBe(4);
  });

  it("move along points, hide on Escape and leave other keys", () => {
    const line = chartOf({ kind: "line", series: [{ values: [1, 2, 3] }] });
    expect(keyTarget(line, -1, "ArrowRight")).toBe(0);
    expect(keyTarget(line, 2, "ArrowRight")).toBe(2);
    expect(keyTarget(line, 0, "ArrowLeft")).toBe(0);
    expect(keyTarget(line, -1, "End")).toBe(2);
    expect(keyTarget(line, 1, "Escape")).toBeNull();
    expect(keyTarget(line, 1, "a")).toBeUndefined();
  });
});

describe("a chart's accessible name", () => {
  it("says a line's points and its highest value, a donut's slices and a heatmap's size", () => {
    expect(summaryOf(chartOf({ kind: "line", label: "CPU", unit: "ms", series: [{ values: [1, 9, 3] }] }), "en")).toBe("CPU, 3 points, highest 9 ms");
    expect(summaryOf(chartOf({ kind: "bar", label: "Runs", categories: ["Mon"], series: [{ values: [4] }] }), "en")).toBe("Runs, 1 point, highest 4");
    expect(summaryOf(chartOf({ kind: "donut", label: "Disk", series: [{ name: "a", values: [1] }, { name: "b", values: [3] }] }), "en")).toBe("Disk, a: 1, b: 3");
    expect(summaryOf(ragged, "en")).toBe("2 × 3");
  });
});

describe("a chart, drawn", () => {
  let dispose: (() => void) | undefined;
  afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

  function draw(dir: "ltr" | "rtl") {
    const host = document.createElement("div");
    host.dir = dir;
    document.body.append(host);
    dispose = render(() => createComponent(Chart, { model: ragged }), host);
    const box = host.querySelector<HTMLElement>("[tabindex]");
    if (!box) throw new Error("no focusable chart");
    return { host, box };
  }

  it("shows the last cell of a ragged heatmap on End", () => {
    const { host, box } = draw("ltr");
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true }));
    expect(host.querySelector("[data-chart-tip]")?.textContent).toContain("4");
  });

  it("says each cell the keys move to in its live region, not only the first", () => {
    const { host, box } = draw("ltr");
    const said = () => host.querySelector("[aria-live]")?.textContent ?? "";
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true, cancelable: true }));
    const first = said();
    expect(first).toContain("1");
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true, cancelable: true }));
    expect(said()).not.toBe(first);
    expect(said()).toContain("4");
  });

  it("places its tooltip by the plot's own sides, in right-to-left too", () => {
    const { host, box } = draw("rtl");
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true, cancelable: true }));
    const tip = host.querySelector<HTMLElement>("[data-chart-tip]");
    if (!tip) throw new Error("no tooltip");
    expect(tip.style.left !== "" || tip.style.right !== "").toBe(true);
    expect(tip.getAttribute("style")).not.toContain("inset-inline");
  });
});
