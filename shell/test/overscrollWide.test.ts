// Two page-level looks: the root never runs Chromium's elastic overscroll (a wheel past a pane's
// end shifted the whole app by a few px), and a tab page cuts a box with a width of its own (a
// live mockup's `ui-scroll` with `contentWidth`) to the room left when taller, so its sideways bar
// stays in view (WIDE_PAGE, ui/plugins/viewLook.ts).

import { describe, expect, it } from "vitest";
import baseCss from "../src/styles/base.css?raw";
import { TAB_PAGE } from "../src/ui/plugins/viewLook";
import { SCROLL_WIDE } from "../src/ui/lib/displayLook";

describe("the root", () => {
  it("does not overscroll", () => {
    expect(baseCss).toMatch(/html \{ overscroll-behavior: none; \}/);
  });
});

describe("a tab page with a wide box", () => {
  const classes = TAB_PAGE.split(" ");

  it("is a column down to the box, through the stacks and the panel that hold it", () => {
    for (const rule of [
      "[&:has(.ui-scroll-wide)>.remote-view]:flex",
      "[&:has(.ui-scroll-wide)>.remote-view>.remote-root]:flex-col",
      "[&_.ui-stack:has(.ui-scroll-wide)]:min-block-0",
      "[&_.ui-panel:has(>.ui-scroll-wide)]:flex-[0_1_auto]",
      "[&_.ui-scroll-wide]:flex-[0_1_auto]",
    ]) expect(classes, rule).toContain(rule);
  });

  it("keeps the panel at least 17rem tall, or its content's height when shorter", () => {
    expect(classes).toContain("[&_.ui-panel:has(>.ui-scroll-wide)]:min-block-[calc-size(max-content,min(size,17rem))]");
  });

  it("gives the same minimum where the engine has no `calc-size`, by the panel's automatic minimum", () => {
    const fallback = "not-supports-[min-block-size:calc-size(max-content,size)]:[&_:is(.ui-stack,.remote-root)>.ui-panel:has(>.ui-scroll-wide)]";
    for (const rule of ["block-[17rem]", "basis-[content]", "min-block-[auto]", "overflow-clip"]) expect(classes, rule).toContain(`${fallback}:${rule}`);
  });

  it("leaves the box as tall as its content elsewhere", () => {
    expect(SCROLL_WIDE).toContain("flex-none");
  });
});
