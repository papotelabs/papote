// The grid, scroll box, table, progress bar, empty state and avatar of the contract
// (packages/plugin/src/display.ts): their entries in COMPONENTS and the types a view's nodes take.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";
import { MAX_GRID_COLUMNS, MAX_GRID_ROWS, MAX_SCROLL_CONTENT_WIDTH, MAX_TABLE_COLUMNS } from "../src/display";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("the display components", () => {
  it("has the grid, scroll box, table, progress bar, empty state and avatar, with their parent rules and no events but the grid's", () => {
    expect(COMPONENTS["ui-grid-cell"]).toMatchObject({ props: ["column", "row", "columns", "rows", "key", "label"], within: ["ui-grid"] });
    expect(COMPONENTS["ui-table"]).toMatchObject({ props: expect.arrayContaining(["label", "columns"]) as string[], only: ["ui-table-row"] });
    expect(COMPONENTS["ui-table-row"]).toMatchObject({ children: true, within: ["ui-table"] });
    for (const tag of ["ui-grid-cell", "ui-grid-handle", "ui-scroll", "ui-table-row", "ui-progress", "ui-empty", "ui-avatar"] as const) {
      expect(COMPONENTS[tag].events).toEqual([]);
    }
    expect(COMPONENTS["ui-progress"].children).toBe(false);
    expect(COMPONENTS["ui-avatar"].children).toBe(false);
    expect([MAX_GRID_COLUMNS, MAX_TABLE_COLUMNS]).toEqual([12, 64]);
    const v = createView(port);
    const grid = v.el("ui-grid", { columns: 4, gap: 3 }, [
      v.el("ui-grid-cell", { column: 1, row: 1, columns: 2, rows: 3 }, [v.el("ui-text", {}, ["Runs"])]),
      v.el("ui-text", {}, ["Next free cell"]),
    ]);
    const table = v.el("ui-table", { label: "Rolls", columns: [{ label: "Dice" }, { label: "Total", align: "end" }] }, [
      v.el("ui-table-row", {}, ["2d6", v.el("ui-badge", { tone: "success" }, ["7"])]),
    ]);
    const bar = v.el("ui-progress", { label: "Indexing", value: 3, max: 8 });
    expectTypeOf<ComponentProps["ui-progress"]["value"]>().toEqualTypeOf<number | null | undefined>();
    expectTypeOf<ComponentProps["ui-avatar"]["shape"]>().toEqualTypeOf<"circle" | "square" | undefined>();
    const empty = v.el("ui-empty", { title: "No rolls yet", text: "Roll to start.", icon: "dices" }, [v.el("ui-button", {}, ["Roll"])]);
    const face = v.el("ui-avatar", { name: "Ada", size: "small" });
    const box = v.el("ui-scroll", { label: "History" }, [table]);
    expect(COMPONENTS["ui-scroll"].props).toEqual(["label", "contentWidth"]);
    expectTypeOf<ComponentProps["ui-scroll"]["contentWidth"]>().toEqualTypeOf<number | undefined>();
    expect(MAX_SCROLL_CONTENT_WIDTH).toBe(4000);
    expect(v.el("ui-scroll", { label: "Mockup", contentWidth: 1440 }).tag).toBe("ui-scroll");
    expect([grid, box, bar, empty, face].map((n) => n.tag)).toEqual(["ui-grid", "ui-scroll", "ui-progress", "ui-empty", "ui-avatar"]);
  });
});

describe("the editable grid", () => {
  it("takes fixed rows, an editable mode and keyed cells, and sends move and resize", () => {
    expect(COMPONENTS["ui-grid"]).toEqual({ props: ["columns", "gap", "fixedRows", "fold", "editable", "maxRows", "label", "roving", "rovingKey"], events: ["move", "resize", "page"], children: true });
    expect(COMPONENTS["ui-grid-handle"]).toEqual({ props: [], events: [], children: true });
    expect(MAX_GRID_ROWS).toBe(12);
    const moves: unknown[] = [];
    const v = createView(port);
    const grid = v.el("ui-grid", { columns: 4, fixedRows: true, fold: false, editable: true, maxRows: 8, label: "Panels of Today" }, [
      v.el("ui-grid-cell", { key: "p_1", label: "Runs", column: 3, row: 1, columns: 2, rows: "fit" }, [
        v.el("ui-stack", {}, [v.el("ui-grid-handle", {}, ["Runs"])]),
      ]),
    ], {
      move: (p) => { moves.push(p); },
      resize: (p) => { moves.push(p); },
    });
    expect(grid.events).toEqual(["move", "resize"]);
    expectTypeOf<ComponentEvents["ui-grid"]["move"]>().toEqualTypeOf<{ key: string; column: number; row: number }>();
    expectTypeOf<ComponentEvents["ui-grid"]["resize"]>().toEqualTypeOf<{ key: string; columns: number; rows: number | "fit" }>();
    expectTypeOf<ComponentProps["ui-grid-cell"]["rows"]>().toEqualTypeOf<number | "fit" | undefined>();
  });
});

describe("the roving grid", () => {
  it("takes `roving` and the key of the cell that holds the tab stop, and sends `page`", () => {
    const v = createView(port);
    const day = (key: string) => v.el("ui-grid-cell", { key }, [v.el("ui-panel", {}, [v.el("ui-button", { emphasis: "low" }, [key.slice(-2)])])]);
    const grid = v.el("ui-grid", { columns: 7, gap: 1, fold: false, roving: true, rovingKey: "2026-12-28", label: "December 2026" }, [
      v.el("ui-text", {}, ["Mon"]),
      day("2026-12-28"),
      day("2026-12-29"),
    ], { page: (p) => { expectTypeOf(p).toEqualTypeOf<{ key: string; step: -1 | 1; shift: boolean }>(); } });
    expect(grid.tag).toBe("ui-grid");
    expect(grid.events).toEqual(["page"]);
    expectTypeOf<ComponentEvents["ui-grid"]["page"]>().toEqualTypeOf<{ key: string; step: -1 | 1; shift: boolean }>();
    expectTypeOf<ComponentProps["ui-grid"]["roving"]>().toEqualTypeOf<boolean | undefined>();
    expectTypeOf<ComponentProps["ui-grid"]["rovingKey"]>().toEqualTypeOf<string | undefined>();
  });
});
