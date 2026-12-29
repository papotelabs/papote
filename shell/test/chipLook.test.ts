// `ui-chip`'s options for Git's branch switcher: a filled `warning` tone, `dashed`, `mono`, a
// `label` cut with an ellipsis, `maxWidth` and `minWidth` (ui/lib/chipLook.ts, plugins/components.ts).

import { describe, expect, it } from "vitest";
import { CHIP_MAX_WIDTH, chipMaxWidthOf, chipMinWidthOf } from "../src/plugins/components";
import { ViewTree } from "../src/plugins/tree";
import { chipCaretLook, chipLabelLook, chipLook, chipMaxWidthStyle, chipMinWidthStyle } from "../src/ui/lib/chipLook";

const base = { tone: "neutral", selected: false, size: "small", pressable: true, dashed: false } as const;
const classes = (s: string) => s.split(/\s+/);

describe("chipLook", () => {
  it("fills a warning chip amber, its text the tone's, with no accent on hover", () => {
    const c = classes(chipLook({ ...base, tone: "warning" }));
    expect(c).toEqual(expect.arrayContaining(["border-pending-border", "bg-pending-bg", "text-pending-text", "hover:border-current"]));
    expect(c).not.toContain("text-muted");
    expect(c).not.toContain("hover:text-accent-text");
  });

  it("fills danger and success in their tones too", () => {
    expect(classes(chipLook({ ...base, tone: "danger" }))).toEqual(expect.arrayContaining(["bg-bad-bg", "text-bad-text"]));
    expect(classes(chipLook({ ...base, tone: "success" }))).toEqual(expect.arrayContaining(["bg-ok-bg", "text-ok-text"]));
  });

  it("keeps the plain and primary looks as they were", () => {
    expect(classes(chipLook(base))).toEqual(expect.arrayContaining(["border-border", "bg-surface", "text-muted", "hover:border-accent"]));
    expect(classes(chipLook({ ...base, tone: "primary" }))).toEqual(expect.arrayContaining(["border-accent", "text-accent-text"]));
    expect(classes(chipLook({ ...base, size: "large" }))).toContain("text-text");
  });

  it("draws a selected chip in the accent whatever its tone", () => {
    expect(classes(chipLook({ ...base, tone: "warning", selected: true }))).toEqual(expect.arrayContaining(["border-accent", "bg-accent-soft"]));
  });

  it("dashes the border when dashed, and only then", () => {
    expect(classes(chipLook({ ...base, dashed: true }))).toContain("border-dashed");
    expect(classes(chipLook(base))).not.toContain("border-dashed");
  });

  it("squares the shared edge of a joined pair: the first keeps its end border as the divider, the second drops its start border", () => {
    const start = classes(chipLook({ ...base, join: "start" }));
    expect(start).toEqual(expect.arrayContaining(["rounded-s-pill", "rounded-e-none", "border"]));
    expect(start).not.toContain("rounded-pill");
    const end = classes(chipLook({ ...base, join: "end" }));
    expect(end).toEqual(expect.arrayContaining(["rounded-e-pill", "rounded-s-none", "border-s-0"]));
    expect(end).not.toContain("rounded-pill");
    expect(classes(chipLook(base))).toContain("rounded-pill");
  });

  it("lets the chip shrink, and gives a pressable one a touch target", () => {
    expect(classes(chipLook(base))).toContain("min-inline-0");
    expect(classes(chipLook(base))).toContain("max-regular:min-block-[44px]");
    expect(classes(chipLook({ ...base, pressable: false }))).not.toContain("max-regular:min-block-[44px]");
  });
});

describe("chipLabelLook", () => {
  const label = { tone: "neutral", selected: false, mono: false, dashed: false } as const;

  it("cuts the label with an ellipsis, in the body colour on a plain chip", () => {
    expect(classes(chipLabelLook(label))).toEqual(expect.arrayContaining(["ui-chip-label", "min-inline-0", "truncate", "text-text", "font-semibold"]));
  });

  it("is monospace with mono, lighter when dashed, the tone's colour on a filled chip", () => {
    expect(classes(chipLabelLook({ ...label, mono: true }))).toContain("font-mono");
    expect(classes(chipLabelLook(label))).not.toContain("font-mono");
    expect(classes(chipLabelLook({ ...label, dashed: true }))).toContain("font-medium");
    expect(classes(chipLabelLook({ ...label, tone: "warning" }))).not.toContain("text-text");
  });
});

describe("chipCaretLook", () => {
  it("is muted on a plain chip and the tone's on a filled one", () => {
    expect(classes(chipCaretLook("neutral", false))).toContain("text-muted");
    expect(classes(chipCaretLook("warning", false))).not.toContain("text-muted");
  });
});

describe("maxWidth", () => {
  it("keeps a width in rem within the bounds", () => {
    expect(chipMaxWidthOf(16)).toBe(16);
    expect(chipMaxWidthOf(9.5)).toBe(9.5);
    expect(chipMaxWidthOf(CHIP_MAX_WIDTH.min)).toBe(CHIP_MAX_WIDTH.min);
    expect(chipMaxWidthOf(CHIP_MAX_WIDTH.max)).toBe(CHIP_MAX_WIDTH.max);
  });

  it("reads anything else as none", () => {
    for (const bad of [undefined, null, "16", "16rem", 0, 3.9, 40.5, -1, Number.NaN, Number.POSITIVE_INFINITY, {}, []]) expect(chipMaxWidthOf(bad)).toBeUndefined();
  });

  it("is written in rem", () => {
    expect(chipMaxWidthStyle(9.5)).toBe("9.5rem");
    expect(chipMaxWidthStyle(undefined)).toBeUndefined();
  });

  it("is a prop a ui-chip is accepted with, beside label, mono and dashed", () => {
    const tree = new ViewTree();
    const chip = { id: "c", kind: "element", tag: "ui-chip", props: { label: "main", mono: true, dashed: true, maxWidth: 16, minWidth: 8, tone: "warning", caret: true }, events: ["press"], children: [] };
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: chip }])).toEqual([]);
  });
});

describe("minWidth", () => {
  it("has the bounds of maxWidth", () => {
    expect(chipMinWidthOf(8)).toBe(8);
    expect(chipMinWidthOf(CHIP_MAX_WIDTH.min)).toBe(CHIP_MAX_WIDTH.min);
    expect(chipMinWidthOf(CHIP_MAX_WIDTH.max)).toBe(CHIP_MAX_WIDTH.max);
    for (const bad of [undefined, "8", 3.9, 40.5, Number.NaN, {}]) expect(chipMinWidthOf(bad)).toBeUndefined();
  });

  it("is never wider than maxWidth, and a plain length (a percentage would reserve nothing in the top bar)", () => {
    expect(chipMinWidthStyle(8)).toBe("8rem");
    expect(chipMinWidthStyle(12, 9.5)).toBe("9.5rem");
    expect(chipMinWidthStyle(8, 22)).toBe("8rem");
    expect(chipMinWidthStyle(undefined, 22)).toBeUndefined();
  });

  it("puts the caret at the end edge of a chip wider than its content", () => {
    expect(classes(chipCaretLook("neutral", false))).toContain("ms-auto");
  });
});
