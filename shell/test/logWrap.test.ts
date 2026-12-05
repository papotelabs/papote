// Wrapping a log (wiki: Log widget, "Wrapping"): rows of one height with wrap off; with wrap on,
// heights estimated from cells over columns (tabs, wide characters) until measured, the tops
// built again, the row at a place found by its top.

import { describe, expect, it } from "vitest";
import { cellWidth } from "../src/log/cells";
import { estimateHeight, RowLayout } from "../src/log/layout";

function rows(lengths: readonly number[], columns: number, rowH: number) {
  return { count: lengths.length, lineAt: (i: number) => i + 1, estimate: (line: number) => estimateHeight(lengths[line - 1] ?? 0, columns, rowH) };
}

describe("cells", () => {
  it("counts ASCII as one cell, tabs to the next stop of 8, wide characters and emoji as two", () => {
    expect(cellWidth("abc")).toBe(3);
    expect(cellWidth("a\tb")).toBe(9);
    expect(cellWidth("\t\t")).toBe(16);
    expect(cellWidth("日本語")).toBe(6);
    expect(cellWidth("ｱ全角")).toBe(5);
    expect(cellWidth("ok 👍🏽")).toBe(5);
    expect(cellWidth("é")).toBe(1);
  });
});

describe("row layout", () => {
  it("wrap off: every row one height, places by arithmetic", () => {
    const l = new RowLayout();
    l.configure(rows([10, 500, 3], 80, 22), 22, false);
    expect(l.height).toBe(66);
    expect(l.top(2)).toBe(44);
    expect(l.indexAt(30)).toBe(1);
    expect(l.indexAt(10_000)).toBe(2);
  });

  it("wrap on: a long line takes the rows its cells need, until it is measured", () => {
    const l = new RowLayout();
    l.configure(rows([10, 500, 3], 80, 22), 22, true);
    // 500 cells over 80 columns: 7 rows.
    expect(l.heightOf(1)).toBe(7 * 22);
    expect(l.height).toBe(22 + 154 + 22);
    expect(l.indexAt(22 + 100)).toBe(1);
    expect(l.indexAt(22 + 154)).toBe(2);
    expect(l.measure(2, 130)).toBe(true);
    expect(l.heightOf(1)).toBe(130);
    expect(l.top(2)).toBe(152);
    expect(l.measure(2, 130)).toBe(false);
  });

  it("forgets measured heights when the width changes, and when wrap is turned off and on", () => {
    const l = new RowLayout();
    const src = rows([200], 100, 22);
    l.configure(src, 22, true);
    l.measure(1, 200);
    expect(l.height).toBe(200);
    l.forgetMeasured();
    expect(l.height).toBe(44);
    l.measure(1, 200);
    l.configure(src, 22, false);
    expect(l.height).toBe(22);
    l.configure(src, 22, true);
    expect(l.height).toBe(44);
  });

  it("keeps 100,000 rows cheap to place", () => {
    const lengths = Array.from({ length: 100_000 }, (_, i) => (i % 7) * 40);
    const l = new RowLayout();
    const start = performance.now();
    l.configure(rows(lengths, 60, 22), 22, true);
    const h = l.height;
    const i = l.indexAt(h / 2);
    expect(l.top(i)).toBeLessThanOrEqual(h / 2);
    expect(l.top(i + 1)).toBeGreaterThan(h / 2);
    expect(performance.now() - start).toBeLessThan(200);
  });
});
