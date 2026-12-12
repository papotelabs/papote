import { describe, expect, it } from "vitest";
import { revealArgs, selectArgs } from "../src/editor/reveal";
import { markdownScrollToOf, placeAt, scrollTopOf } from "../src/ui/lib/markdownScroll";

describe("reveal arguments", () => {
  it("keeps today's defaults: centred, the cursor moves", () => {
    expect(revealArgs({ line: 4 })).toEqual({ line: 4, to: undefined, col: undefined, ring: false, align: "center", top: 0, cursor: true });
  });

  it("reads the older center: false as nearest", () => {
    expect(revealArgs({ line: 4, center: false })?.align).toBe("nearest");
  });

  it("lets align win over center", () => {
    expect(revealArgs({ line: 4, center: false, align: "start" })?.align).toBe("start");
    expect(revealArgs({ line: 4, align: "sideways" })?.align).toBe("center");
  });

  it("takes top only with start, and cursor: false", () => {
    expect(revealArgs({ line: 9, align: "start", top: 7, cursor: false })).toMatchObject({ align: "start", top: 7, cursor: false });
    expect(revealArgs({ line: 9, align: "center", top: 7 })?.top).toBe(0);
    expect(revealArgs({ line: 9, align: "start", top: "7" })?.top).toBe(0);
  });

  it("refuses a reveal without a line", () => {
    expect(revealArgs({ line: "3" })).toBeNull();
    expect(revealArgs({})).toBeNull();
  });
});

describe("select arguments", () => {
  it("focuses and scrolls by default", () => {
    expect(selectArgs({ anchor: { line: 2, col: 1 } })).toEqual({ anchor: { line: 2, col: 1 }, head: null, focus: true, scroll: true });
  });

  it("can neither focus nor scroll", () => {
    expect(selectArgs({ anchor: { line: 2 }, head: { line: 3, col: 4 }, focus: false, scroll: false })).toEqual({
      anchor: { line: 2, col: 0 },
      head: { line: 3, col: 4 },
      focus: false,
      scroll: false,
    });
  });

  it("refuses a select without an anchor", () => {
    expect(selectArgs({ head: { line: 1, col: 0 } })).toBeNull();
  });
});

describe("a Markdown document's place", () => {
  // Three blocks with gaps between them, as the column's gap draws them.
  const boxes = [{ top: 0, bottom: 40 }, { top: 52, bottom: 300 }, { top: 312, bottom: 340 }];

  it("names the block at the top edge and how far into it", () => {
    expect(placeAt(boxes, 0)).toEqual({ block: 0, top: 0 });
    expect(placeAt(boxes, 100)).toEqual({ block: 1, top: 48 });
    expect(placeAt(boxes, 330.4)).toEqual({ block: 2, top: 18 });
  });

  it("takes the next block when the edge falls in a gap", () => {
    expect(placeAt(boxes, 45)).toEqual({ block: 1, top: 0 });
  });

  it("stays on the last block past the end, and is 0, 0 when empty", () => {
    expect(placeAt(boxes, 999).block).toBe(2);
    expect(placeAt([], 50)).toEqual({ block: 0, top: 0 });
  });

  it("goes back to a place it gave", () => {
    for (const at of [0, 17, 100, 299, 320]) {
      const place = placeAt(boxes, at);
      expect(scrollTopOf(boxes, place.block, place.top)).toBe(Math.max(at, boxes[place.block]?.top ?? 0));
    }
  });

  it("clamps a block past the end and has nowhere to go without blocks", () => {
    expect(scrollTopOf(boxes, 9, 5)).toBe(317);
    expect(scrollTopOf(boxes, -3, 0)).toBe(0);
    expect(scrollTopOf([], 0, 0)).toBeNull();
  });
});

describe("a Markdown scrollTo prop", () => {
  it("needs a seq and keeps only well-typed fields", () => {
    expect(markdownScrollToOf({ block: 3 })).toBeUndefined();
    expect(markdownScrollToOf([1])).toBeUndefined();
    expect(markdownScrollToOf({ seq: 2, block: 3, top: 12, anchor: "setup" })).toEqual({ seq: 2, block: 3, top: 12, anchor: "setup" });
    expect(markdownScrollToOf({ seq: 2, block: "3", top: Number.NaN, anchor: "" })).toEqual({ seq: 2 });
  });
});
