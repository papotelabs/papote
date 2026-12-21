// A fixed-height dashboard panel's body (`ui-grid-cell` > `ui-panel` > `ui-scroll`) fills the
// panel down to its edge, uncapped; a scroll box deeper in the panel and a `fit` cell keep theirs.

import { describe, expect, it } from "vitest";
import { GRID_CELL_FIT, GRID_CELL_FIXED, SCROLL, panelLook } from "../src/ui/lib/displayLook";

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
    expect(panelLook({})).not.toContain("ui-scroll");
    expect(classes(panelLook({}))).toEqual(expect.arrayContaining(["flex", "flex-col"]));
  });
});
