import { describe, expect, it } from "vitest";
import { NO_SELECTION, extend, inListOrder, pick, sameKeys, selectAll, type Selection } from "../src/ui/lib/selection";

const keys = ["a", "b", "c", "d", "e"];
const plain = { toggle: false, range: false };
const ctrl = { toggle: true, range: false };
const shift = { toggle: false, range: true };
const both = { toggle: true, range: true };

describe("a click on a SelectList row", () => {
  it("selects that row alone and makes it the anchor", () => {
    const sel: Selection = { selected: ["a", "c"], anchor: "a" };
    expect(pick(keys, sel, 3, plain, true)).toEqual({ selected: ["d"], anchor: "d" });
  });

  it("with Ctrl toggles one row and moves the anchor to it", () => {
    const one = pick(keys, NO_SELECTION, 1, plain, true);
    const two = pick(keys, one, 3, ctrl, true);
    expect(two).toEqual({ selected: ["b", "d"], anchor: "d" });
    expect(pick(keys, two, 1, ctrl, true)).toEqual({ selected: ["d"], anchor: "b" });
  });

  it("with Shift takes the range from the anchor, either way, and keeps the anchor", () => {
    const start = pick(keys, NO_SELECTION, 1, plain, true);
    const down = pick(keys, start, 3, shift, true);
    expect(down).toEqual({ selected: ["b", "c", "d"], anchor: "b" });
    // A second Shift click replaces the range, from the same anchor.
    expect(pick(keys, down, 0, shift, true)).toEqual({ selected: ["a", "b"], anchor: "b" });
  });

  it("with Ctrl and Shift adds the range to what was selected", () => {
    const sel: Selection = { selected: ["e"], anchor: "a" };
    expect(pick(keys, sel, 2, both, true)).toEqual({ selected: ["a", "b", "c", "e"], anchor: "a" });
  });

  it("with Shift and no anchor selects the row alone", () => {
    expect(pick(keys, NO_SELECTION, 2, shift, true)).toEqual({ selected: ["c"], anchor: "c" });
  });

  it("follows the anchor's key when the list reorders", () => {
    const sel = pick(keys, NO_SELECTION, 1, plain, true);
    const moved = ["e", "d", "c", "b", "a"];
    expect(pick(moved, sel, 1, shift, true)).toEqual({ selected: ["d", "c", "b"], anchor: "b" });
  });

  it("treats an anchor no longer listed as none", () => {
    const sel: Selection = { selected: ["z"], anchor: "z" };
    expect(pick(keys, sel, 2, shift, true)).toEqual({ selected: ["c"], anchor: "c" });
  });

  it("selects one row at a time in a single-select list, whatever the keys held", () => {
    const sel = pick(keys, NO_SELECTION, 0, plain, false);
    expect(pick(keys, sel, 2, ctrl, false)).toEqual({ selected: ["c"], anchor: "c" });
    expect(pick(keys, sel, 3, shift, false)).toEqual({ selected: ["d"], anchor: "d" });
  });

  it("leaves the selection alone for an index outside the list", () => {
    const sel: Selection = { selected: ["a"], anchor: "a" };
    expect(pick(keys, sel, 9, plain, true)).toBe(sel);
    expect(pick([], sel, 0, plain, true)).toBe(sel);
  });
});

describe("Shift and an arrow", () => {
  it("starts the range at the row focus left when there is no anchor", () => {
    expect(extend(keys, NO_SELECTION, 1, 2, true)).toEqual({ selected: ["b", "c"], anchor: "b" });
  });

  it("starts at the row focus left once the selection was cleared, not at the old anchor", () => {
    expect(extend(keys, { selected: [], anchor: "a" }, 3, 4, true)).toEqual({ selected: ["d", "e"], anchor: "d" });
  });

  it("grows and shrinks the range from the anchor", () => {
    const one = extend(keys, NO_SELECTION, 2, 3, true);
    const two = extend(keys, one, 3, 4, true);
    expect(two.selected).toEqual(["c", "d", "e"]);
    const back = extend(keys, two, 4, 1, true);
    expect(back).toEqual({ selected: ["b", "c"], anchor: "c" });
  });

  it("selects the row moved to alone in a single-select list", () => {
    expect(extend(keys, NO_SELECTION, 1, 2, false)).toEqual({ selected: ["c"], anchor: "c" });
  });
});

describe("the whole selection", () => {
  it("Ctrl+A selects every row and keeps the anchor", () => {
    expect(selectAll(keys, { selected: ["b"], anchor: "b" })).toEqual({ selected: keys, anchor: "b" });
  });

  it("is given in the list's order, without the rows no longer listed", () => {
    expect(inListOrder(keys, ["d", "gone", "a"])).toEqual(["a", "d"]);
    expect(inListOrder(keys, [])).toEqual([]);
  });

  it("compares by keys and order", () => {
    expect(sameKeys(["a", "b"], ["a", "b"])).toBe(true);
    expect(sameKeys(["a", "b"], ["b", "a"])).toBe(false);
    expect(sameKeys(["a"], ["a", "b"])).toBe(false);
  });
});
