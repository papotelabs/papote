// How narrow a Markdown table's columns may get (state/markdownTable.ts): a least width from each
// column's longest cell. How the browser lays the table out from them is checked on the screen.

import { describe, expect, it } from "vitest";
import { documentMarkdown, type MdInline } from "../src/state/markdown";
import { CELL_PAD_CH, MAX_COLUMN_CH, columnMinWidths } from "../src/state/markdownTable";

const text = (value: string): MdInline[] => [{ t: "text", value }];

/** The least widths of the first table of `md`. */
function widthsOf(md: string): number[] {
  const table = documentMarkdown(md, 0, true).find((b) => b.t === "table");
  if (table?.t !== "table") throw new Error("no table");
  return columnMinWidths(table.head, table.rows);
}

describe("columnMinWidths", () => {
  it("keeps a short column as narrow as its longest cell, and caps a column of sentences", () => {
    const md = "| # | Finding | Done |\n|---|---|---|\n| 1 | The table is cut at the right with no scroll bar in sight | Yes |\n| 12 | Short | Not yet |";
    expect(widthsOf(md)).toEqual([2 + CELL_PAD_CH, MAX_COLUMN_CH + CELL_PAD_CH, "Not yet".length + CELL_PAD_CH]);
  });

  it("counts the header's text too", () => {
    expect(columnMinWidths([text("Approval level"), text("#")], [[text("Ask"), text("1")]])).toEqual(["Approval level".length + CELL_PAD_CH, 1 + CELL_PAD_CH]);
  });

  it("reads a cell's text through its emphasis, code and links, a chip as its label or target", () => {
    const cell: MdInline[] = [
      { t: "strong", children: [{ t: "text", value: "ab" }] },
      { t: "code", value: "cd" },
      { t: "link", kind: "external", href: "https://example.com/a/very/long/address", title: null, children: [{ t: "text", value: "ef" }] },
    ];
    expect(columnMinWidths([], [[cell]])).toEqual([6 + CELL_PAD_CH]);
    expect(columnMinWidths([], [[[{ t: "wiki", href: "file:src/main.rs", label: "entry" }]], [[{ t: "wiki", href: "Plan", label: null }]]])).toEqual([5 + CELL_PAD_CH]);
  });

  it("measures the longest line of a cell with line breaks, without the spaces around it", () => {
    expect(columnMinWidths([], [[[{ t: "text", value: "  one  " }, { t: "break" }, { t: "text", value: "three" }]]])).toEqual([5 + CELL_PAD_CH]);
  });

  it("gives no minimum to a column without text", () => {
    expect(columnMinWidths([text(""), text("a")], [[[], text("")]])).toEqual([0, 1 + CELL_PAD_CH]);
    expect(columnMinWidths([], [])).toEqual([]);
  });

  it("has a width for every column of a ragged table, with or without a header", () => {
    expect(columnMinWidths([], [[text("a")], [text("b"), text("cc"), text("ddd")]])).toEqual([1 + CELL_PAD_CH, 2 + CELL_PAD_CH, 3 + CELL_PAD_CH]);
  });
});
