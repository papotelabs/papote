// The library's prop readers (src/plugins/components.ts) and the contract components added for
// the shell's own screens: `ui-text-area`, `ui-segmented`, `ui-chip`, `emphasis` on `ui-button`,
// `justify` on `ui-row`, and the inset (`pad`, `padInline`, `padBlock`) of `ui-stack` and `ui-row`.

import { describe, expect, it } from "vitest";
import { TEXT_AREA_ROWS, justifyOf, padStepOf, rowsOf } from "../src/plugins/components";
import { inset } from "../src/ui/lib/look";
import { ViewTree } from "../src/plugins/tree";

const text = (id: string, data: string) => ({ id, kind: "text", data });
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = []) => ({
  id, kind: "element", tag, props, events, children,
});
const insert = (parent: string, index: number, node: unknown) => ({ op: "insert", parent, index, node });

describe("rowsOf", () => {
  it("keeps a whole number of lines within the bounds", () => {
    expect(rowsOf(4)).toBe(4);
    expect(rowsOf("6")).toBe(6);
    expect(rowsOf(0)).toBe(TEXT_AREA_ROWS.min);
    expect(rowsOf(500)).toBe(TEXT_AREA_ROWS.max);
  });

  it("falls back for anything that is not a whole number", () => {
    for (const bad of [undefined, null, "", " ", "two", 2.5, Number.NaN, {}, []]) expect(rowsOf(bad)).toBe(TEXT_AREA_ROWS.fallback);
  });
});

describe("justifyOf", () => {
  it("keeps start, between and end", () => {
    for (const j of ["start", "between", "end"] as const) expect(justifyOf(j)).toBe(j);
  });

  it("reads anything else as none: the row starts at the start", () => {
    for (const bad of [undefined, null, "", "center", "space-between", "END", 1, {}, []]) expect(justifyOf(bad)).toBeUndefined();
  });

  it("is a prop a ui-row is accepted with", () => {
    const tree = new ViewTree();
    expect(tree.apply([insert("~", 0, el("r", "ui-row", { justify: "between", wrap: true }))])).toEqual([]);
    expect(tree.nodes.r).toMatchObject({ tag: "ui-row", props: { justify: "between" } });
  });
});

describe("padStepOf and the inset of a stack or a row", () => {
  it("keeps a step of the scale, as a number or its text", () => {
    for (const step of [0, 1, 2, 3, 4, 5, 6] as const) expect(padStepOf(step)).toBe(step);
    expect(padStepOf("3")).toBe(3);
  });

  it("reads anything else as no inset", () => {
    for (const bad of [undefined, null, "", " ", "x", -1, 7, 2.5, "4px", Number.NaN, {}, []]) expect(padStepOf(bad)).toBeUndefined();
  });

  it("pads both axes with pad, each axis overriding it", () => {
    expect(inset({})).toBe("");
    expect(inset({ pad: 2 })).toBe("px-2 py-2");
    expect(inset({ pad: 2, padInline: 4 })).toBe("px-4 py-2");
    expect(inset({ padBlock: 1 })).toBe("py-1");
    expect(inset({ pad: 3, padInline: 0 })).toBe("px-0 py-3");
  });

  it("is a prop a ui-stack and a ui-row are accepted with", () => {
    const tree = new ViewTree();
    expect(tree.apply([
      insert("~", 0, el("r", "ui-row", { pad: 2, padInline: 3, padBlock: 1 })),
      insert("~", 1, el("s", "ui-stack", { pad: 4 })),
    ])).toEqual([]);
    expect(tree.nodes.r).toMatchObject({ tag: "ui-row", props: { pad: 2, padInline: 3, padBlock: 1 } });
  });
});

describe("the components added for the shell", () => {
  it("are accepted with their props and events", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("a", "ui-text-area", { label: "Notes", rows: 4, value: "" }, [], ["input", "submit"])),
      insert("~", 1, el("s", "ui-segmented", { label: "Effort", value: "low", options: [{ value: "low", label: "low" }] }, [], ["change"])),
      insert("~", 2, el("c", "ui-chip", { selected: true, tone: "primary" }, [text("ct", "Examples")], ["press"])),
      insert("~", 3, el("b", "ui-button", { emphasis: "low" }, [text("bt", "Cancel")], ["press"])),
    ]);
    expect(refused).toEqual([]);
    expect(tree.nodes.c).toMatchObject({ tag: "ui-chip", children: ["ct"] });
  });

  it("refuse what the contract does not list", () => {
    const tree = new ViewTree();
    const refused = tree.apply([
      insert("~", 0, el("s", "ui-segmented", { label: "x", options: [], color: "red" })),
      insert("~", 1, el("a", "ui-text-area", {}, [text("t", "children are not allowed")])),
    ]);
    expect(refused).toHaveLength(2);
  });
});
