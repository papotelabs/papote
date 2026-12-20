import { describe, expect, it } from "vitest";
import { applyMove, compareOf, dropTarget, focusTarget, groupSlices, pageOf, pageWindow, sortItems, stepTarget } from "../src/ui/lib/listOrder";

const byNumber = (a: number, b: number) => a - b;

describe("sorting a SelectList", () => {
  it("orders by the comparator, reversed when descending", () => {
    expect(sortItems([3, 1, 2], byNumber, "ascending")).toEqual([1, 2, 3]);
    expect(sortItems([3, 1, 2], byNumber, "descending")).toEqual([3, 2, 1]);
  });

  it("keeps the order of equal items, and the very array without a comparator", () => {
    const items = [{ k: "a", n: 1 }, { k: "b", n: 0 }, { k: "c", n: 1 }];
    expect(sortItems(items, (x, y) => x.n - y.n, "ascending").map((i) => i.k)).toEqual(["b", "a", "c"]);
    expect(sortItems(items, undefined, "descending")).toBe(items);
  });

  it("compares by an option's compareIn over the items when it has one, else by its compare", () => {
    const plain = { id: "n", label: "N", compare: byNumber };
    expect(compareOf(plain, [1, 2])).toBe(byNumber);
    expect(compareOf(undefined, [1, 2])).toBeUndefined();
    // Distance to the items' largest: a compare that needs the items sorted together.
    const far = { ...plain, compareIn: (items: readonly number[]) => (a: number, b: number) => (Math.max(...items) - a) - (Math.max(...items) - b) };
    expect(sortItems([3, 1, 2], compareOf(far, [3, 1, 2]), "ascending")).toEqual([3, 2, 1]);
  });
});

describe("the pages of a SelectList", () => {
  it("cuts the rows by the page size, the last page short", () => {
    expect(pageWindow(25, 10, 2)).toEqual({ page: 2, count: 3, from: 20, to: 25 });
  });

  it("clamps the page to those there are, one empty page for no rows", () => {
    expect(pageWindow(25, 10, 7)).toEqual({ page: 2, count: 3, from: 20, to: 25 });
    expect(pageWindow(25, 10, -1)).toEqual({ page: 0, count: 3, from: 0, to: 10 });
    expect(pageWindow(0, 10, 3)).toEqual({ page: 0, count: 1, from: 0, to: 0 });
  });

  it("is one page of every row without a page size", () => {
    expect(pageWindow(25, undefined, 3)).toEqual({ page: 0, count: 1, from: 0, to: 25 });
    expect(pageOf(24, undefined)).toBe(0);
    expect(pageOf(24, 10)).toBe(2);
  });

  it("shows the part of each group the page reaches", () => {
    // Groups of 4, 0, 5 and 3 rows; the second page of 5 holds rows 5 to 9: four of the third group, one of the last.
    expect(groupSlices([4, 0, 5, 3], pageWindow(12, 5, 1))).toEqual([[4, 4], [0, 0], [1, 5], [0, 1]]);
  });
});

describe("focus on a page", () => {
  const second = pageWindow(25, 10, 1); // rows 10 to 19

  it("moves within the page", () => {
    expect(focusTarget("ArrowDown", 12, second, 25, 5)).toBe(13);
    expect(focusTarget("ArrowDown", 19, second, 25, 5)).toBe(19);
    expect(focusTarget("ArrowUp", 10, second, 25, 5)).toBe(10);
    expect(focusTarget("Home", 15, second, 25, 5)).toBe(10);
    expect(focusTarget("End", 15, second, 25, 5)).toBe(19);
  });

  it("turns the page with Page Down on its last row and Page Up on its first", () => {
    expect(focusTarget("PageDown", 19, second, 25, 5)).toBe(20);
    expect(focusTarget("PageUp", 10, second, 25, 5)).toBe(9);
    expect(focusTarget("PageDown", 12, second, 25, 5)).toBe(16);
  });

  it("stays on the first and last pages' edges", () => {
    expect(focusTarget("PageUp", 0, pageWindow(25, 10, 0), 25, 5)).toBe(0);
    expect(focusTarget("PageDown", 24, pageWindow(25, 10, 2), 25, 5)).toBe(24);
  });

  it("starts on the page when the focused row is on another, and ignores other keys", () => {
    expect(focusTarget("ArrowDown", 3, second, 25, 5)).toBe(10);
    expect(focusTarget("a", 12, second, 25, 5)).toBeNull();
  });
});

describe("moving rows by drag", () => {
  const flat = [["a", "b", "c", "d", "e"]];

  it("puts the rows before or after the row dropped on", () => {
    const before = dropTarget(flat, ["b"], "d", "before", false);
    expect(before).toEqual({ group: 0, index: 2, before: "d" });
    expect(applyMove(flat, ["b"], before ?? { group: 0, index: 0, before: null })).toEqual([["a", "c", "b", "d", "e"]]);
    expect(dropTarget(flat, ["b"], "e", "after", false)).toEqual({ group: 0, index: 4, before: null });
  });

  it("gathers a scattered selection where it is dropped", () => {
    const to = dropTarget(flat, ["a", "c"], "e", "before", false);
    expect(to).toEqual({ group: 0, index: 2, before: "e" });
    expect(applyMove(flat, ["a", "c"], to ?? { group: 0, index: 0, before: null })).toEqual([["b", "d", "a", "c", "e"]]);
  });

  it("does nothing on a moved row or where the rows already are", () => {
    expect(dropTarget(flat, ["b", "c"], "c", "after", false)).toBeNull();
    expect(dropTarget(flat, ["b"], "c", "before", false)).toBeNull();
    expect(dropTarget(flat, ["b"], "a", "after", false)).toBeNull();
  });

  it("keeps rows in their group unless moving across groups is allowed", () => {
    const groups = [["a", "b"], ["c", "d"]];
    expect(dropTarget(groups, ["a"], "d", "before", false)).toBeNull();
    const to = dropTarget(groups, ["a"], "d", "before", true);
    expect(to).toEqual({ group: 1, index: 1, before: "d" });
    expect(applyMove(groups, ["a"], to ?? { group: 0, index: 0, before: null })).toEqual([["b"], ["c", "a", "d"]]);
  });
});

describe("moving rows by Alt+arrow", () => {
  const flat = [["a", "b", "c", "d", "e"]];
  const moved = (groups: string[][], keys: string[], step: -1 | 1, across = false) => {
    const to = stepTarget(groups, keys, step, across);
    return to === null ? null : applyMove(groups, keys, to);
  };

  it("moves one row past its neighbour", () => {
    expect(moved(flat, ["c"], -1)).toEqual([["a", "c", "b", "d", "e"]]);
    expect(moved(flat, ["c"], 1)).toEqual([["a", "b", "d", "c", "e"]]);
  });

  it("moves a block together", () => {
    expect(moved(flat, ["b", "c"], 1)).toEqual([["a", "d", "b", "c", "e"]]);
    expect(moved(flat, ["b", "c"], -1)).toEqual([["b", "c", "a", "d", "e"]]);
  });

  it("gathers a scattered selection past the next row", () => {
    expect(moved(flat, ["b", "d"], -1)).toEqual([["b", "d", "a", "c", "e"]]);
    expect(moved(flat, ["b", "d"], 1)).toEqual([["a", "c", "e", "b", "d"]]);
  });

  it("gathers at the edge, and does nothing when already gathered there", () => {
    expect(moved(flat, ["a", "c"], -1)).toEqual([["a", "c", "b", "d", "e"]]);
    expect(stepTarget(flat, ["a", "b"], -1, false)).toBeNull();
    expect(stepTarget(flat, ["e"], 1, false)).toBeNull();
  });

  it("crosses into the next or previous group only when allowed", () => {
    const groups = [["a", "b"], ["c", "d"]];
    expect(stepTarget(groups, ["b"], 1, false)).toBeNull();
    expect(moved(groups, ["b"], 1, true)).toEqual([["a"], ["b", "c", "d"]]);
    expect(moved(groups, ["c"], -1, true)).toEqual([["a", "b", "c"], ["d"]]);
    expect(stepTarget(groups, ["b", "c"], 1, false)).toBeNull();
  });
});
