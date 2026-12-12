// A drop on the editable grid, read as untrusted and placed with the ported functions; and which
// frames a redraw keeps in the tree.

import { describe, expect, it } from "vitest";
import { placed, type Box, type Placed } from "../shared/layout.ts";
import { moved, readMove, readResize, resized } from "../views/drop.ts";
import { keptInOrder } from "../views/grid.ts";

const layout = (...boxes: Box[]): Placed<Box>[] => placed(boxes);
const where = (ps: readonly Placed<Box>[] | null) => ps?.map((p) => `${p.id}@${p.row},${p.column}:${p.width}x${p.height}`);

const a: Box = { id: "a", width: 2, height: 2, column: 1, row: 1 };
const b: Box = { id: "b", width: 2, height: "fit", column: 3, row: 1 };
const c: Box = { id: "c", width: 4, height: 1, column: 1, row: 3 };

describe("reading a drop", () => {
  it("takes a move within the grid, and refuses what is not one", () => {
    expect(readMove({ key: "a", column: 2, row: 3 })).toEqual({ key: "a", column: 2, row: 3 });
    expect(readMove({ key: "a", column: 9, row: 0 })).toEqual({ key: "a", column: 4, row: 1 });
    expect(readMove({ key: "a", column: "2", row: 3 })).toBeNull();
    expect(readMove({ column: 2, row: 3 })).toBeNull();
    expect(readMove(null)).toBeNull();
    expect(readMove([1, 2])).toBeNull();
  });

  it("clamps a resize to 1 to 4 columns and to fit or 1 to 8 rows", () => {
    expect(readResize({ key: "a", columns: 9, rows: 20 })).toEqual({ key: "a", columns: 4, rows: 8 });
    expect(readResize({ key: "a", columns: 0, rows: 0 })).toEqual({ key: "a", columns: 1, rows: 1 });
    expect(readResize({ key: "a", columns: 2.6, rows: "fit" })).toEqual({ key: "a", columns: 3, rows: "fit" });
    expect(readResize({ key: "a", columns: 2, rows: "tall" })).toBeNull();
    expect(readResize({ key: "a", columns: Number.NaN, rows: 2 })).toBeNull();
  });
});

describe("placing a drop", () => {
  it("puts a moved panel where it was dropped and pushes the others down", () => {
    expect(where(moved(layout(a, b, c), { key: "b", column: 1, row: 1 }))).toEqual(["b@1,1:2xfit", "a@2,1:2x2", "c@4,1:4x1"]);
  });

  it("keeps a moved panel inside the grid", () => {
    expect(where(moved(layout(a, b, c), { key: "a", column: 4, row: 6 }))).toEqual(["b@1,3:2xfit", "c@3,1:4x1", "a@6,3:2x2"]);
  });

  it("resizes a panel where it stands, pushing what it now reaches", () => {
    expect(where(resized(layout(a, b, c), { key: "a", columns: 4, rows: 3 }))).toEqual(["a@1,1:4x3", "b@4,3:2xfit", "c@5,1:4x1"]);
    expect(where(resized(layout(a, b, c), { key: "a", columns: 2, rows: "fit" }))).toEqual(["a@1,1:2xfit", "b@1,3:2xfit", "c@3,1:4x1"]);
  });

  it("answers nothing for a drop that changes nothing, or a panel not there", () => {
    expect(moved(layout(a, b, c), { key: "a", column: 1, row: 1 })).toBeNull();
    expect(resized(layout(a, b, c), { key: "b", columns: 2, rows: "fit" })).toBeNull();
    expect(moved(layout(a, b, c), { key: "z", column: 1, row: 9 })).toBeNull();
    expect(resized(layout(a, b, c), { key: "z", columns: 1, rows: 1 })).toBeNull();
  });
});

describe("the frames a redraw keeps", () => {
  const kept = (old: string, next: string, pin: string | null = null) => [...keptInOrder([...old], [...next], pin)].join("");

  it("keeps every frame whose order holds", () => {
    expect(kept("abc", "abc")).toBe("abc");
    expect(kept("abcd", "abdc")).toBe("abd");
  });

  it("keeps the panel just moved, earlier or later, and as many others as it can", () => {
    expect(kept("abc", "cab", "c")).toBe("c");
    expect(kept("abcd", "dabc", "d")).toBe("d");
    expect(kept("abcd", "bcad", "a")).toBe("ad");
    expect(kept("abcd", "bacd", "a")).toBe("acd");
  });

  it("ignores a pin not drawn", () => {
    expect(kept("ab", "ba", "z")).toBe("b");
  });
});
