// The shared `keep` prop: listed once beside COMPONENTS, taken by every tag, a name of 1 to 200
// characters with no control character (a view builds it from its items: `"scroll:" + path`).

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, KEEP_NAME_MAX, componentSpec, isKeepName, isSharedProp, sharedPropFault, type NodeProps, type Tag } from "../src/components";

describe("the keep prop", () => {
  it("is the shared one on every tag: none has a prop of that name", () => {
    for (const tag of Object.keys(COMPONENTS) as Tag[]) {
      const spec = componentSpec(tag);
      expect(spec !== undefined && isSharedProp(spec, "keep"), tag).toBe(true);
    }
  });

  it("takes 1 to 200 characters with no control character, anything else refused", () => {
    for (const ok of ["a", "scroll:src/a b.ts", "zoom/é/日本", "x".repeat(KEEP_NAME_MAX)]) expect(isKeepName(ok), ok).toBe(true);
    for (const bad of ["", "x".repeat(KEEP_NAME_MAX + 1), "a\nb", "a\u0000", "a\u007f", "a\u0085", 3, null]) expect(isKeepName(bad), String(bad)).toBe(false);
    const splitter = COMPONENTS["ui-splitter"];
    expect(sharedPropFault(splitter, "keep", "a\tb")).toMatch(/keep/);
    expect(sharedPropFault(splitter, "keep", 7)).toMatch(/keep/);
    expect(sharedPropFault(splitter, "keep", "panes")).toBeNull();
    expect(sharedPropFault(splitter, "keep", null)).toBeNull();
  });

  it("types on every node", () => {
    expectTypeOf<NodeProps<"ui-scroll">["keep"]>().toEqualTypeOf<string | undefined>();
  });
});
