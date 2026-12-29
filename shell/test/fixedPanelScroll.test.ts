// A fixed-height dashboard panel's body (`ui-grid-cell` > `ui-panel` > `ui-scroll`) fills the
// panel down to its edge, uncapped; a scroll box deeper in the panel and a `fit` cell keep theirs.
// And the other looks of a dashboard's cells: a `fit` cell's height, a Note's Markdown, a panel's
// head, the outline's word (ui/lib/displayLook.ts, gridEditLook.ts).

import { describe, expect, it } from "vitest";
import { GRID, GRID_CELL, GRID_CELL_DOC, GRID_CELL_FIT, GRID_CELL_FIXED, GRID_CELL_HEAD, GRID_FIXED_ROWS, SCROLL, panelLook } from "../src/ui/lib/displayLook";
import { GRID_HANDLE, GRID_HANDLE_LABEL, GRID_KEYS, GRID_OUTLINE, GRID_OUTLINE_WORD_AT } from "../src/ui/lib/gridEditLook";

const classes = (s: string) => s.split(/\s+/);

describe("a fixed panel's scroll box", () => {
  it("grows in the panel's column and lifts its 24rem cap, on the panel's own box only", () => {
    expect(classes(GRID_CELL_FIXED)).toEqual(expect.arrayContaining([
      "[&>.ui-panel>.ui-scroll]:flex-[1_1_auto]",
      "[&>.ui-panel>.ui-scroll]:min-block-0",
      "[&>.ui-panel>.ui-scroll]:[--scroll-max:none]",
    ]));
    // Never a descendant selector, which would uncap a table or scroll box nested in the body.
    expect(GRID_CELL_FIXED).not.toMatch(/\[&_[^\]]*ui-scroll/);
  });

  // What is absolute in the box (a link's `sr-only` words, a lent view's live regions) is laid out
  // against the nearest positioned box: the scroll box itself, not the panel around it, which
  // would then overflow and scroll as a whole, its head with it.
  it("is positioned, so what is absolute in it scrolls with it and never overflows the panel", () => {
    expect(classes(SCROLL)).toEqual(expect.arrayContaining(["relative", "overflow-auto"]));
  });

  it("leaves the scroll box capped elsewhere and the fit cell and panel unchanged", () => {
    expect(classes(SCROLL)).toContain("max-block-[var(--scroll-max,24rem)]");
    expect(GRID_CELL_FIT).not.toContain("ui-scroll");
    // The panel's one rule on a scroll box is for the wide one (`contentWidth`), never for a plain one.
    expect(classes(panelLook({})).filter((c) => c.includes("ui-scroll"))).toEqual(["has-[>.ui-scroll-wide]:flex-none"]);
    expect(classes(panelLook({}))).toEqual(expect.arrayContaining(["flex", "flex-col"]));
  });
});

describe("a fit cell of a fixed-rows grid", () => {
  it("is as tall as its content, a row at least, at the top of its row, its panel filling it", () => {
    expect(classes(GRID_CELL_FIT)).toEqual(["self-start", "min-block-[var(--grid-row)]", "[&>*]:flex-1"]);
    // The grid still stretches every other cell: a fixed one by its own height, a plain grid's by its row.
    expect(classes(GRID)).toContain("items-stretch");
    expect(GRID_CELL).not.toContain("self-start");
    expect(GRID_CELL_FIXED).not.toContain("self-start");
    // Positioned, so the corner grip is laid out against the cell, now its panel's own box.
    expect(classes(GRID_CELL)).toContain("relative");
  });

  it("marks its grid for the page around, which then keeps the stacks at their content's height", () => {
    expect(classes(GRID_FIXED_ROWS)).toContain("ui-grid-fixed");
    expect(GRID).not.toContain("ui-grid-fixed");
  });
});

describe("a Markdown document in a dashboard's panel", () => {
  const c = classes(GRID_CELL_DOC);

  it("drops the tab page's edge padding and margins, each rule outweighing the page's", () => {
    expect(c).toEqual(expect.arrayContaining(["[&_.ui-panel_.ui-markdown]:mx-0", "[&_.ui-panel_.ui-markdown]:px-0", "[&_.ui-panel_.ui-markdown]:pbs-0"]));
    expect(c).toEqual(expect.arrayContaining(["[&_.ui-panel_.ui-markdown>article]:pe-0", "[&_.ui-panel_.ui-markdown>article]:pbe-0"]));
    // The page's rules are `[&_.ui-markdown]:…`: one class less than every rule here.
    for (const k of c) expect(k.startsWith("[&_.ui-panel_.ui-markdown")).toBe(true);
  });

  it("writes in the panels' small size, its headings scaled to it and without their own margin", () => {
    expect(c).toEqual(expect.arrayContaining([
      "[&_.ui-panel_.ui-markdown>article]:text-sm",
      "[&_.ui-panel_.ui-markdown_h1]:text-[1.0625rem]",
      "[&_.ui-panel_.ui-markdown_h2]:text-md",
      "[&_.ui-panel_.ui-markdown_:is(h3,h4,h5,h6)]:text-sm",
      "[&_.ui-panel_.ui-markdown_:is(h1,h2,h3)]:mbs-0",
    ]));
  });
});

describe("a panel's head, its title beside its actions", () => {
  it("lets the handle's row and heading shrink, and keeps what follows the row whole", () => {
    expect(classes(GRID_CELL_HEAD)).toEqual([
      "[&_.ui-row:has(>.ui-grid-handle,>.ui-heading>.ui-grid-handle)]:min-inline-0",
      "[&_.ui-row>.ui-row:has(>.ui-grid-handle,>.ui-heading>.ui-grid-handle)~*]:shrink-0",
      "[&_.ui-heading:has(>.ui-grid-handle)]:min-inline-0",
    ]);
  });

  // A head whose row holds the handle itself is followed, in the panel's column, by the body:
  // that one must still shrink, or a fixed panel's scroll box would not scroll.
  it("never stops what follows a head in the panel's column from shrinking", () => {
    for (const k of classes(GRID_CELL_HEAD).filter((c) => c.endsWith(":shrink-0"))) expect(k.startsWith("[&_.ui-row>.ui-row:has(")).toBe(true);
  });

  it("cuts the title in the handle, which is never wider than its heading", () => {
    expect(classes(GRID_HANDLE)).toEqual(expect.arrayContaining(["inline-flex", "min-inline-0", "max-inline-full"]));
    expect(classes(GRID_HANDLE_LABEL)).toEqual(["min-inline-0", "truncate"]);
  });
});

describe("an outline's word and the keys note", () => {
  it("puts a resize's word at the bottom start, a move's at the top start", () => {
    expect(GRID_OUTLINE_WORD_AT).toEqual({ move: "items-start", resize: "items-end" });
    expect(GRID_OUTLINE).not.toMatch(/\bitems-/);
    expect(classes(GRID_OUTLINE)).toContain("flex");
  });

  it("keeps the keys note under the cell's head, above every layer of the grid", () => {
    expect(classes(GRID_KEYS)).toEqual(expect.arrayContaining(["absolute", "inset-bs-[2.6rem]", "z-[21]"]));
  });
});
