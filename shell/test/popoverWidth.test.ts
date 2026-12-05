// `ui-popover`'s `width` and `compactWidth` (plugins/components.ts, ui/lib/popoverLook.ts): a
// fixed width in rem, steady as the content changes, and the window's width at compact size.

import { describe, expect, it } from "vitest";
import { POPOVER_WIDTH, compactWidthOf, popoverWidthOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";
import { popoverWidthLook, popoverWidthStyle } from "../src/ui/lib/popoverLook";

const classes = (s: string) => s.split(/\s+/);

describe("popoverWidthOf", () => {
  it("keeps a width in rem within the bounds", () => {
    expect(popoverWidthOf(23)).toBe(23);
    expect(popoverWidthOf(18.5)).toBe(18.5);
    expect(popoverWidthOf(POPOVER_WIDTH.min)).toBe(POPOVER_WIDTH.min);
    expect(popoverWidthOf(POPOVER_WIDTH.max)).toBe(POPOVER_WIDTH.max);
  });

  it("reads anything else as none", () => {
    for (const bad of [undefined, null, "23", "23rem", 0, 9.9, 40.5, -1, Number.NaN, Number.POSITIVE_INFINITY, {}, []]) expect(popoverWidthOf(bad)).toBeUndefined();
  });
});

describe("compactWidthOf", () => {
  it("knows fill and nothing else", () => {
    expect(compactWidthOf("fill")).toBe("fill");
    for (const bad of [undefined, null, "", "full", "FILL", true, 1]) expect(compactWidthOf(bad)).toBeUndefined();
  });
});

describe("popoverWidthLook", () => {
  it("sizes to its content between 14rem and 26rem without a width", () => {
    const c = classes(popoverWidthLook(undefined, undefined));
    expect(c).toEqual(["min-inline-[14rem]", "max-inline-[min(26rem,calc(100vw-16px))]"]);
  });

  it("takes the width it is given, and drops the content bounds that would fight it", () => {
    const c = classes(popoverWidthLook(23, undefined));
    expect(c).toContain("inline-(--ui-pop-w)");
    expect(c).not.toContain("min-inline-[14rem]");
    expect(c.some((k) => k.startsWith("max-inline-"))).toBe(false);
  });

  it("fills the window less its margins at compact size with fill, with or without a width", () => {
    for (const width of [undefined, 23]) {
      const c = classes(popoverWidthLook(width, "fill"));
      expect(c).toEqual(expect.arrayContaining(["max-regular:inline-[calc(100vw-16px)]", "max-regular:min-inline-0", "max-regular:max-inline-none"]));
    }
    expect(popoverWidthLook(23, undefined)).not.toContain("max-regular:");
  });
});

describe("popoverWidthStyle", () => {
  it("carries the width in rem, never wider than the window less its margins", () => {
    expect(popoverWidthStyle(23)).toEqual({ "--ui-pop-w": "min(23rem, calc(100vw - 16px))" });
    expect(popoverWidthStyle(undefined)).toEqual({});
  });
});

describe("ui-popover props", () => {
  it("accepts width and compactWidth", () => {
    const tree = new ViewTree();
    const chip = { id: "c", kind: "element", tag: "ui-chip", props: { caret: true }, events: ["press"], children: [] };
    const pop = { id: "p", kind: "element", tag: "ui-popover", props: { anchor: "c", label: "Branches", width: 23, compactWidth: "fill" }, events: ["close"], children: [] };
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: chip }, { op: "insert", parent: "~", index: 1, node: pop }])).toEqual([]);
  });
});
