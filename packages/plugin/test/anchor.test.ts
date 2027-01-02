// The shared `anchor` prop (wiki: Show links, "Plugin tabs"): listed once beside COMPONENTS, taken
// by every tag's node; a tag's own `anchor` (`ui-popover`, `ui-menu`: the node they open at) wins.

import { describe, expect, expectTypeOf, it } from "vitest";
import { ANCHOR_PATTERN, COMPONENTS, SHARED_PROPS, componentSpec, isSharedProp, sharedPropFault, takesProp, type NodeProps, type Tag } from "../src/components";

/** The tags whose own `anchor` is the node an overlay opens at. */
const OWN_ANCHOR: readonly string[] = ["ui-menu", "ui-popover"];

describe("the anchor prop", () => {
  it("is shared, taken by every tag, and the shared one on all but the overlays that own the name", () => {
    expect(SHARED_PROPS).toEqual(["anchor", "keep"]);
    for (const tag of Object.keys(COMPONENTS) as Tag[]) {
      const spec = componentSpec(tag);
      expect(spec !== undefined && takesProp(spec, "anchor"), tag).toBe(true);
      expect(spec !== undefined && isSharedProp(spec, "anchor"), tag).toBe(!OWN_ANCHOR.includes(tag));
    }
  });

  it("is letters, digits, _ and -, 1 to 64", () => {
    for (const ok of ["add-script", "A_1", "x".repeat(64)]) expect(ANCHOR_PATTERN.test(ok), ok).toBe(true);
    for (const bad of ["", "a.b", "a b", "x".repeat(65), "é"]) expect(ANCHOR_PATTERN.test(bad), bad).toBe(false);
    const button = COMPONENTS["ui-button"];
    expect(sharedPropFault(button, "anchor", "a.b")).toMatch(/anchor/);
    expect(sharedPropFault(button, "anchor", 3)).toMatch(/anchor/);
    expect(sharedPropFault(button, "anchor", "ok")).toBeNull();
    expect(sharedPropFault(button, "anchor", null)).toBeNull();
    expect(sharedPropFault(button, "label", 3)).toBeNull();
    // A popover's own anchor, a node's id, is not checked as a place.
    expect(sharedPropFault(COMPONENTS["ui-popover"], "anchor", "n.1")).toBeNull();
  });

  it("types on every node, a tag's own prop winning", () => {
    expectTypeOf<NodeProps<"ui-button">["anchor"]>().toEqualTypeOf<string | undefined>();
    expectTypeOf<NodeProps<"ui-divider">>().toExtend<{ anchor?: string }>();
    expectTypeOf<NodeProps<"ui-popover">["anchor"]>().toEqualTypeOf<string>();
  });
});
