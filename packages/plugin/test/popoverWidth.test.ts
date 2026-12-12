// `ui-popover`'s `width` (in rem) and `compactWidth` (`fill`) in the contract: its entry in
// COMPONENTS and the types a view's node takes.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentProps } from "../src/components";
import { createView, type Port } from "../src/view/view";

const port: Port = { postMessage: () => undefined, addEventListener: () => undefined };

describe("ui-popover's width", () => {
  it("lists width and compactWidth among its props", () => {
    expect(COMPONENTS["ui-popover"].props).toEqual(["open", "anchor", "placement", "label", "width", "compactWidth"]);
    expectTypeOf<ComponentProps["ui-popover"]["width"]>().toEqualTypeOf<number | undefined>();
    expectTypeOf<ComponentProps["ui-popover"]["compactWidth"]>().toEqualTypeOf<"fill" | undefined>();
  });

  it("builds a picker's popover with both", () => {
    const v = createView(port);
    const chip = v.el("ui-chip", { caret: true, label: "main" });
    const pop = v.el("ui-popover", { anchor: chip.id, label: "Branches", width: 23, compactWidth: "fill" });
    expect(pop.props).toMatchObject({ width: 23, compactWidth: "fill" });
  });
});
