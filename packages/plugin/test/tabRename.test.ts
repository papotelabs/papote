// The contract of what the Terminal plugin's tabs needed: a ⋯ on a tab with a menu (no new prop),
// a double-click (`activate`), an inline rename (`editing`, `maxLength`, `rename`, `renamecancel`),
// and a text field's `autoFocus` and `maxLength`.

import { describe, expect, expectTypeOf, it } from "vitest";
import { COMPONENTS, type ComponentEvents, type ComponentProps } from "../src/components";

describe("ui-tab's inline rename", () => {
  it("takes editing and maxLength, and keeps every prop it had", () => {
    expect(COMPONENTS["ui-tab"].props).toEqual([
      "key", "label", "icon", "dot", "lock", "preview", "closable", "current", "menu", "menuContext", "editing", "maxLength", "mark",
    ]);
    expectTypeOf<ComponentProps["ui-tab"]["editing"]>().toEqualTypeOf<boolean | undefined>();
    expectTypeOf<ComponentProps["ui-tab"]["maxLength"]>().toEqualTypeOf<number | undefined>();
  });

  it("is told by the strip's rename and renamecancel, each with the tab's key", () => {
    expect(COMPONENTS["ui-tabs"].events).toEqual(expect.arrayContaining(["select", "close", "reorder", "activate", "rename", "renamecancel"]));
    expectTypeOf<ComponentEvents["ui-tabs"]["rename"]>().toEqualTypeOf<{ key: string; value: string }>();
    expectTypeOf<ComponentEvents["ui-tabs"]["renamecancel"]>().toEqualTypeOf<{ key: string }>();
  });
});

describe("ui-tabs activate", () => {
  it("is a double-click on a tab, with its key", () => {
    expectTypeOf<ComponentEvents["ui-tabs"]["activate"]>().toEqualTypeOf<{ key: string }>();
  });
});

describe("ui-text-field autoFocus and maxLength", () => {
  it("are props, optional, so a view that sets neither compiles as before", () => {
    expect(COMPONENTS["ui-text-field"].props).toEqual(expect.arrayContaining(["autoFocus", "maxLength"]));
    expectTypeOf<ComponentProps["ui-text-field"]["autoFocus"]>().toEqualTypeOf<boolean | undefined>();
    expectTypeOf<ComponentProps["ui-text-field"]["maxLength"]>().toEqualTypeOf<number | undefined>();
    expectTypeOf<{ label: string }>().toExtend<ComponentProps["ui-text-field"]>();
  });
});
