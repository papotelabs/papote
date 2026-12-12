// Where one moved row goes (ui/lib/rowMove.ts), and a table's moves over listOrder.ts's targets:
// the index it lands at, an end it cannot pass, and when the view's redraw settles the move.

import { describe, expect, it } from "vitest";
import { dropTarget, stepTarget } from "../src/ui/lib/listOrder";
import { dropIndex, rowMoveOf, rowMoveSettled, stepIndex } from "../src/ui/lib/rowMove";

describe("a virtual list's row move", () => {
  it("lands where it is dropped, counted once the row is taken out", () => {
    // Row 1 dropped before row 4: rows 2 and 3 move up, it lands at 3.
    expect(dropIndex(1, 4, "before", 6)).toBe(3);
    expect(dropIndex(1, 4, "after", 6)).toBe(4);
    expect(dropIndex(4, 1, "before", 6)).toBe(1);
    expect(dropIndex(4, 1, "after", 6)).toBe(2);
  });

  it("is nothing on itself, beside itself, or out of the list", () => {
    expect(dropIndex(2, 2, "before", 6)).toBeNull();
    expect(dropIndex(2, 3, "before", 6)).toBeNull();
    expect(dropIndex(2, 1, "after", 6)).toBeNull();
    expect(dropIndex(-1, 1, "after", 6)).toBeNull();
    expect(dropIndex(1, 9, "after", 6)).toBeNull();
  });

  it("steps one row with Alt+arrows, not past an end", () => {
    expect(stepIndex(2, -1, 5)).toBe(1);
    expect(stepIndex(2, 1, 5)).toBe(3);
    expect(stepIndex(0, -1, 5)).toBeNull();
    expect(stepIndex(4, 1, 5)).toBeNull();
  });
});

describe("a table's row move", () => {
  const order = ["a", "b", "c", "d"];

  it("sends from, to and the row it now stands before", () => {
    const down = stepTarget([order], ["b"], 1, false);
    expect(down && rowMoveOf(order, "b", down)).toEqual({ key: "b", from: 1, to: 2, before: "d" });
    const toEnd = dropTarget([order], ["a"], "d", "after", false);
    expect(toEnd && rowMoveOf(order, "a", toEnd)).toEqual({ key: "a", from: 0, to: 3, before: null });
    const up = dropTarget([order], ["d"], "a", "before", false);
    expect(up && rowMoveOf(order, "d", up)).toEqual({ key: "d", from: 3, to: 0, before: "a" });
  });

  it("sends nothing for a row not among those that move", () => {
    expect(rowMoveOf(order, "total", { group: 0, index: 1, before: "b" })).toBeNull();
  });
});

describe("a move sent to the view", () => {
  it("is settled once the view holds the row at its new index, not before", () => {
    const pending = { key: "b", to: 2 };
    expect(rowMoveSettled(pending, (k) => ["a", "b", "c"].indexOf(k))).toBe(false);
    expect(rowMoveSettled(pending, (k) => ["a", "c", "b"].indexOf(k))).toBe(true);
    // A view that refused the move, or dropped the row, leaves it waiting.
    expect(rowMoveSettled(pending, () => undefined)).toBe(false);
  });
});
