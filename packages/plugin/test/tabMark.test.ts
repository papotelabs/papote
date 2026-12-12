// The contract of a tab's second mark (the Terminal plugin's sessions an agent opened): an
// optional `mark` on `ui-tab`, with an optional icon and text and a required label.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentProps, type TabMark } from "../src/components";

describe("ui-tab's mark", () => {
  it("is a prop of ui-tab", () => {
    expect(COMPONENTS["ui-tab"].props).toContain("mark");
  });

  it("is optional, so a tab without one compiles as before", () => {
    expectTypeOf<ComponentProps["ui-tab"]["mark"]>().toEqualTypeOf<TabMark | undefined>();
    expectTypeOf<{ key: string; label: string }>().toExtend<ComponentProps["ui-tab"]>();
  });

  it("needs a label; its icon and text are optional text", () => {
    expectTypeOf<TabMark>().toEqualTypeOf<{ icon?: string; text?: string; label: string }>();
    expectTypeOf<{ icon: string; text: string }>().not.toExtend<TabMark>();
    expectTypeOf<{ label: string }>().toExtend<TabMark>();
  });
});
