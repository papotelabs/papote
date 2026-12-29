// The grid, scroll box, table, progress bar, empty state and avatar: the readers of their props
// (plugins/components.ts) and the tree's checks of their records against the contract (a grid
// cell only in a grid, a table holding only rows, a row only in a table).

import { describe, expect, it } from "vitest";
import { gridColumnsOf, gridMaxRowsOf, gridPlaceOf, progressOf, tableColumnsOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = []) => ({
  id, kind: "element", tag, props, events: [], children,
});
const txt = (id: string, data: string) => ({ id, kind: "text", data });
const insert = (node: unknown) => ({ op: "insert", parent: "~", index: 0, node });

describe("a grid's columns and a cell's place", () => {
  it("takes 1 to 12 columns, a number or its text; 1 for anything else", () => {
    expect([gridColumnsOf(4), gridColumnsOf("3"), gridColumnsOf(40), gridColumnsOf(0)]).toEqual([4, 3, 12, 1]);
    expect([gridColumnsOf(2.5), gridColumnsOf(""), gridColumnsOf(undefined), gridColumnsOf("4px")]).toEqual([1, 1, 1, 1]);
  });

  it("places a cell where it says, its spans cut at the grid's edge", () => {
    expect(gridPlaceOf({ column: 2, row: 1, columns: 2, rows: 3 }, 4)).toEqual({ column: 2, row: 1, columns: 2, rows: 3 });
    expect(gridPlaceOf({ column: 3, columns: 4 }, 4)).toEqual({ column: 3, row: "auto", columns: 2, rows: 1 });
    expect(gridPlaceOf({ column: 9 }, 4)).toEqual({ column: 4, row: "auto", columns: 1, rows: 1 });
    expect(gridPlaceOf({ row: 5000, rows: 40 }, 4)).toEqual({ column: "auto", row: 1000, columns: 1, rows: 12 });
  });

  it("lets the grid place a cell whose place is missing or not a whole number", () => {
    expect(gridPlaceOf({}, 4)).toEqual({ column: "auto", row: "auto", columns: 1, rows: 1 });
    expect(gridPlaceOf({ column: "first", row: 1.5, columns: -2 }, 4)).toEqual({ column: "auto", row: "auto", columns: 1, rows: 1 });
  });
});

describe("an editable grid's props", () => {
  it("marks a cell that fits its content, one row high", () => {
    expect(gridPlaceOf({ column: 1, row: 2, columns: 2, rows: "fit" }, 4)).toEqual({ column: 1, row: 2, columns: 2, rows: 1, fit: true });
    expect(gridPlaceOf({ column: 1, row: 2, rows: "Fit" }, 4)).toEqual({ column: 1, row: 2, columns: 1, rows: 1 });
  });

  it("takes 1 to 12 rows as the most a resize gives, 12 when absent or bad", () => {
    expect([gridMaxRowsOf(8), gridMaxRowsOf("3"), gridMaxRowsOf(40), gridMaxRowsOf(0), gridMaxRowsOf(undefined), gridMaxRowsOf(2.5)]).toEqual([8, 3, 12, 1, 12, 12]);
  });

  it("takes a handle anywhere in a cell, keyed and labelled cells, and the grid's move and resize events", () => {
    const tree = new ViewTree();
    const grid = { ...el("g", "ui-grid", { columns: 4, editable: true, fixedRows: true, maxRows: 8, label: "Panels" }, [
      el("c", "ui-grid-cell", { key: "p_1", label: "Runs", column: 3, row: 1, columns: 2, rows: "fit" }, [
        el("f", "ui-stack", {}, [el("h", "ui-row", {}, [el("hd", "ui-grid-handle", {}, [txt("ht", "Runs")])])]),
      ]),
    ]), events: ["move", "resize"] };
    expect(tree.apply([insert(grid)])).toEqual([]);
    expect(tree.listens("g", "move")).toBe(true);
    expect(tree.apply([insert(el("h2", "ui-grid-handle", { key: "x" }))])[0]).toMatchObject({ code: "bad-prop" });
  });
});

describe("a grid that keeps its columns", () => {
  it("takes `fold` as a prop of the grid, and refuses it on a cell", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("g", "ui-grid", { columns: 2, fold: false }, [el("c", "ui-grid-cell", { column: 1 })]))])).toEqual([]);
    expect(tree.apply([insert(el("g2", "ui-grid", { columns: 2 }, [el("c2", "ui-grid-cell", { fold: false })]))])[0]).toMatchObject({ code: "bad-prop" });
  });
});

describe("a table's columns", () => {
  it("reads each heading and its alignment, start unless end", () => {
    expect(tableColumnsOf([{ label: "Dice" }, { label: "Total", align: "end" }, { label: 7, align: "middle" }, null])).toEqual([
      { label: "Dice", align: "start" },
      { label: "Total", align: "end" },
      { label: "7", align: "start" },
      { label: "", align: "start" },
    ]);
  });

  it("draws at most 64 columns, and none from a value that is not a list", () => {
    expect(tableColumnsOf(Array.from({ length: 70 }, (_, i) => ({ label: String(i) })))).toHaveLength(64);
    expect(tableColumnsOf({ label: "Dice" })).toEqual([]);
  });
});

describe("a progress bar's value", () => {
  it("keeps the value within 0 and max, max 100 when absent or not above 0", () => {
    expect(progressOf(30, undefined)).toEqual({ value: 30, max: 100 });
    expect(progressOf(12, 8)).toEqual({ value: 8, max: 8 });
    expect(progressOf(-1, 0)).toEqual({ value: 0, max: 100 });
  });

  it("is unknown without a finite number", () => {
    expect([progressOf(undefined, 8), progressOf(null, 8), progressOf("3", 8), progressOf(Number.NaN, 8)]).toEqual([null, null, null, null]);
  });
});

describe("the tree's rules for the new components", () => {
  it("takes a grid with cells and other children, and refuses a cell outside a grid", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("g", "ui-grid", { columns: 4 }, [el("c", "ui-grid-cell", { column: 1, columns: 2 }, [txt("t", "Runs")]), el("x", "ui-text")]))])).toEqual([]);
    const [refused] = tree.apply([insert(el("lost", "ui-grid-cell", { column: 1 }))]);
    expect(refused).toMatchObject({ code: "bad-node", node: "lost" });
  });

  it("takes a table of rows whose children are cells, and refuses anything else in it", () => {
    const tree = new ViewTree();
    const table = el("tb", "ui-table", { label: "Rolls", columns: [{ label: "Dice" }] }, [el("r", "ui-table-row", {}, [txt("d", "2d6"), el("b", "ui-badge", {}, [txt("bt", "7")])])]);
    expect(tree.apply([insert(table)])).toEqual([]);
    expect(tree.apply([insert(el("tb2", "ui-table", { label: "x", columns: [] }, [el("bad", "ui-text")]))])[0]).toMatchObject({ code: "bad-node" });
    expect(tree.apply([insert(el("row", "ui-table-row"))])[0]).toMatchObject({ code: "bad-node", node: "row" });
  });

  it("refuses children in a progress bar or an avatar, and a prop none of them has", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert(el("p", "ui-progress", { label: "Indexing" }, [txt("pt", "3 of 8")]))])[0]).toMatchObject({ code: "bad-node" });
    expect(tree.apply([insert(el("a", "ui-avatar", { name: "Ada", src: "https://example.com/a.png" }))])[0]).toMatchObject({ code: "bad-prop" });
    expect(tree.apply([insert(el("e", "ui-empty", { title: "Nothing yet" }, [el("eb", "ui-button", {}, [txt("ebt", "Add")])]))])).toEqual([]);
    expect(tree.apply([insert(el("ec", "ui-empty", { title: "Not set up", compact: true }))])).toEqual([]);
    expect(tree.apply([insert(el("s", "ui-scroll", { label: "History" }, [txt("st", "…")]))])).toEqual([]);
  });
});
